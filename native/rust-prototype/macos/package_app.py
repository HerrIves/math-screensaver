#!/usr/bin/env python3
"""Package the shared standalone Mac app (never install or alter screen locking)."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import plistlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from build_stamp import verify_build_stamp
TARGETS = {'aarch64-apple-darwin': 'arm64', 'x86_64-apple-darwin': 'x86_64'}


def digest(path):
    with path.open('rb') as stream:
        h = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            h.update(chunk)
        return h.hexdigest()


def licenses(metadata, dest, root=ROOT):
    dest.mkdir(parents=True)
    shutil.copyfile(root.parents[1] / 'LICENSE', dest / 'LICENSE.txt')
    fonts = dest / 'ui-fonts'
    fonts.mkdir()
    for name in ('Hack-Regular.txt', 'UFL.txt'):
        shutil.copyfile(root / 'fonts' / name, fonts / name)
    notices = ['Bundled UI fonts: Hack Regular (MIT and Bitstream Vera), Ubuntu Light (Ubuntu Font Licence 1.0)']
    for crate in sorted(metadata['packages'], key=lambda p: (p['name'], p['version'])):
        if not crate['source']:
            continue
        folder = Path(crate['manifest_path']).parent.resolve()
        name = f"{crate['name']}-{crate['version']}"
        if not re.fullmatch(r'[A-Za-z0-9._+\-]+', name):
            raise ValueError('Unsafe crate name')
        notices.append(f"{name}: {crate.get('license') or 'See license file'}")
        paths = {f for f in folder.iterdir() if f.is_file() and f.name.lower().startswith(('license', 'copying', 'notice', 'copyright'))}
        if crate.get('license_file'):
            paths.add(folder / crate['license_file'])
        for sub in (('licenses',) if crate['name'] == 'epaint' else ('fonts', 'licenses')):
            if (folder / sub).is_dir():
                paths.update(f for f in (folder / sub).rglob('*') if f.is_file() and (f.suffix.lower() in ('.txt', '.md') or f.name.lower().startswith(('license', 'copying', 'notice'))))
        for path in sorted(paths):
            if not path.is_file():
                continue
            resolved = path.resolve()
            resolved.relative_to(folder)
            target = dest / name / resolved.relative_to(folder)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(resolved, target)
    (dest / 'THIRD_PARTY.txt').write_text('\n'.join(notices) + '\n', encoding='utf-8')


def stage(binary, output, metadata, revision, target, toolchain, minimum, root=ROOT):
    if target not in TARGETS or not re.fullmatch(r'[0-9a-f]{40}', revision):
        raise ValueError('Exact revision and supported target required')
    if not toolchain.startswith('rustc 1.101.0 ') or not re.fullmatch(r'\d+\.\d+(?:\.\d+)?', minimum):
        raise ValueError('Pinned Rust and actual minimum OS required')
    if not binary.is_file() or binary.stat().st_size == 0:
        raise ValueError('Empty binary')
    if output.name != 'MathSaver.app' or output.exists() or output.is_symlink():
        raise ValueError('Fresh MathSaver.app path required')
    local = [p for p in metadata['packages'] if p['name'] == 'math-saver-native' and not p['source']]
    if len(local) != 1 or not re.fullmatch(r'\d+\.\d+\.\d+', local[0]['version']):
        raise ValueError('Cannot establish manifest version')
    version = local[0]['version']
    verified_binary = verify_build_stamp(binary, revision, version)
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        bundle = Path(tmp) / output.name
        exe = bundle / 'Contents/MacOS/MathSaver'
        exe.parent.mkdir(parents=True)
        exe.write_bytes(verified_binary)
        exe.chmod(0o755)
        res = bundle / 'Contents/Resources'
        res.mkdir()
        (bundle / 'Contents/Info.plist').write_bytes(plistlib.dumps(dict(
            CFBundleDevelopmentRegion='en', CFBundleExecutable='MathSaver',
            CFBundleIdentifier='io.HerrIves.MathSaver', CFBundleName='MathSaver',
            CFBundleDisplayName='MathSaver', CFBundlePackageType='APPL',
            CFBundleShortVersionString=version, CFBundleVersion=version,
            LSMinimumSystemVersion=minimum, NSHighResolutionCapable=True,
            LSApplicationCategoryType='public.app-category.entertainment')))
        licenses(metadata, res / 'licenses', root)
        (res / 'README.txt').write_text('Owner TEST build of the standalone Rust viewer, not a system .saver. Finder opens fullscreen; Esc exits; --window / --configure available via Terminal. Local ad-hoc signing only, not Developer ID or notarized. Do not bypass macOS protection. No physical Mac or lock-screen acceptance claimed.\n', encoding='utf-8')
        (res / 'BUILD-INFO.json').write_text(json.dumps(dict(source_revision=revision, version=version,
            target=target, architecture=TARGETS[target], rustc_version=toolchain,
            minimum_macos=minimum, pre_sign_binary_sha256=digest(exe),
            pre_sign_binary_bytes=exe.stat().st_size, distribution='owner TEST; ad-hoc signature, not notarized'), indent=2)+'\n')
        if output.exists() or output.is_symlink():
            raise FileExistsError(output)
        bundle.rename(output)


def check_zip(path):
    with zipfile.ZipFile(path) as archive:
        names = set()
        for info in archive.infolist():
            p = PurePosixPath(info.filename)
            if not p.parts or p.parts[0] != 'MathSaver.app' or p.is_absolute() or '..' in p.parts or '\\' in info.filename or info.filename in names or stat.S_ISLNK(info.external_attr >> 16):
                raise ValueError('Unsafe app archive entry: ' + info.filename)
            names.add(info.filename)
        if archive.testzip() is not None or not {'MathSaver.app/Contents/MacOS/MathSaver', 'MathSaver.app/Contents/Info.plist', 'MathSaver.app/Contents/Resources/BUILD-INFO.json'} <= names:
            raise ValueError('Invalid app archive')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary', required=True, type=Path)
    p.add_argument('--target', required=True, choices=TARGETS)
    p.add_argument('--revision', required=True)
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    # The packaging host itself must validate the actual binary, not a claimed target.
    arch = subprocess.check_output(['lipo', '-archs', args.binary], text=True).strip()
    if arch != TARGETS[args.target]:
        raise ValueError('Wrong Mach-O architecture: ' + arch)
    loads = subprocess.check_output(['otool', '-l', args.binary], text=True)
    versions = re.findall(r'cmd LC_BUILD_VERSION\s+cmdsize \d+\s+platform (?:1|MACOS|macOS)\s+minos (\d+\.\d+(?:\.\d+)?)', loads)
    if len(versions) != 1:
        raise ValueError('Cannot establish macOS minimum from Mach-O LC_BUILD_VERSION')
    deps = subprocess.check_output(['otool', '-L', args.binary], text=True)
    for line in deps.splitlines()[1:]:
        if not line.strip().startswith(('/System/Library/', '/usr/lib/')):
            raise ValueError('Non-system library: ' + line)
    metadata = json.loads(subprocess.check_output(['cargo', '+1.101.0', 'metadata', '--locked', '--offline', '--format-version', '1', '--filter-platform', args.target], cwd=ROOT))
    toolchain = subprocess.check_output(['rustup', 'run', '1.101.0', 'rustc', '--version'], text=True).strip()
    if args.output.exists() or args.output.is_symlink() or args.output.suffix != '.zip':
        raise ValueError('Fresh ZIP output required')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as temp:
        app = Path(temp) / 'MathSaver.app'
        stage(args.binary, app, metadata, args.revision, args.target, toolchain, versions[0])
        subprocess.run(['plutil', '-lint', app / 'Contents/Info.plist'], check=True)
        subprocess.run(['codesign', '--force', '--sign', '-', '--timestamp=none', app], check=True)
        subprocess.run(['codesign', '--verify', '--deep', '--strict', app], check=True)
        # Do not request AppleDouble resource-fork entries; all resources above are regular files.
        archive = Path(temp) / 'app.zip'
        subprocess.run(['ditto', '-c', '-k', '--norsrc', '--keepParent', app, archive], check=True)
        check_zip(archive)
        # Verify the exact unzipped signed artifact, not merely the staging dir.
        unpack = Path(temp) / 'unpacked'
        subprocess.run(['ditto', '-x', '-k', archive, unpack], check=True)
        subprocess.run(['codesign', '--verify', '--deep', '--strict', unpack / 'MathSaver.app'], check=True)
        if digest(unpack / 'MathSaver.app/Contents/MacOS/MathSaver') != digest(app / 'Contents/MacOS/MathSaver'):
            raise ValueError('Archive changed signed binary')
        with args.output.open('xb') as f, archive.open('rb') as source:
            shutil.copyfileobj(source, f)
    print(deps, f'macOS minimum {versions[0]}, {arch}, SHA256 {digest(args.output)}')


if __name__ == '__main__':
    main()
