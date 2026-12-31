#!/usr/bin/env python3
"""Build a read-only universal Mac disk image from two verified TEST packages."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'macos'))
from package_app import check_zip, digest, TARGETS
from build_stamp import verify_build_stamp

EXEC = Path('Contents/MacOS/MathSaver')
INFO = Path('Contents/Resources/BUILD-INFO.json')
PLIST = Path('Contents/Info.plist')
LICENSES = Path('Contents/Resources/licenses')
SIGNATURE = Path('Contents/_CodeSignature')
README = ('MathSaver 1.0.0\n\n'
          'Drag MathSaver.app to Applications, then open it in Finder. Esc exits.\n'
          'This is a standalone animated viewer, not a system .saver or lock screen.\n'
          'Ad-hoc signed only: no Developer ID signature and not notarized. macOS may '
          'block opening it. Do not disable or bypass macOS security protections.\n'
          'Native hosted tests are not physical Mac, Finder, or lock-screen acceptance.\n'
          'Includes Intel x86_64 and Apple Silicon arm64 in one application.\n')


def command(tool, *args, **kwargs):
    return subprocess.check_output(['/usr/bin/' + tool, *map(str, args)], text=True,
                                   **kwargs)


def verified_zip(folder, target):
    package = folder / f'MathSaver-TEST-{target}.zip'
    # Match exactly one signed-off package checksum; do not interpret arbitrary paths.
    receipt = (folder / 'SHA256SUMS.txt').read_text().splitlines()
    expected = [line.split()[0] for line in receipt
                if re.fullmatch(r'[0-9a-f]{64}  \./' + re.escape(package.name), line)]
    if len(expected) != 1 or digest(package) != expected[0]:
        raise ValueError(f'Package hash mismatch: {target}')
    if not (folder / 'SMOKE-STATUS.txt').read_text().startswith('PASS: offscreen only;'):
        raise ValueError(f'Upstream smoke unsuccessful: {target}')
    if 'metal' not in (folder / 'smoke.log').read_text().lower():
        raise ValueError(f'Upstream Metal missing: {target}')
    check_zip(package)
    return package


def verify_app(app, architectures, revision, version, native=False):
    found = set(command('lipo', '-archs', app / EXEC).split())
    if found != set(architectures):
        raise ValueError(f'Wrong architecture set: {found}')
    p = plistlib.loads((app / PLIST).read_bytes())
    for key, expected in {
        'CFBundleExecutable': 'MathSaver', 'CFBundleIdentifier': 'io.HerrIves.MathSaver',
        'CFBundlePackageType': 'APPL', 'CFBundleShortVersionString': version,
        'CFBundleVersion': version,
    }.items():
        if p.get(key) != expected:
            raise ValueError(f'Wrong plist field {key}')
    stamp = json.loads((app / INFO).read_text())
    if (stamp.get('source_revision'), stamp.get('version')) != (revision, version):
        raise ValueError('Wrong source identity')
    if stamp.get('minimum_macos') != p.get('LSMinimumSystemVersion'):
        raise ValueError('Wrong minimum macOS metadata')
    if not (app / LICENSES / 'LICENSE.txt').is_file():
        raise ValueError('Missing notices')
    command('codesign', '--verify', '--deep', '--strict', '--all-architectures', app)
    if native:
        verify_build_stamp(app / EXEC, revision, version)
    return p, stamp


def tree_hashes(app):
    return {str(p.relative_to(app)): digest(p) for p in app.rglob('*') if p.is_file()}


def build(args):
    with tempfile.TemporaryDirectory() as temp:
        temp = Path(temp)
        source = {}
        for target, arch in TARGETS.items():
            package = verified_zip(args.inputs / target, target)
            unpack = temp / arch
            command('ditto', '-x', '-k', package, unpack)
            app = unpack / 'MathSaver.app'
            plist, stamp = verify_app(app, [arch], args.revision, args.version)
            if (stamp.get('target'), stamp.get('architecture')) != (target, arch):
                raise ValueError('Source target mismatch')
            if not stamp.get('rustc_version', '').startswith('rustc 1.101.0 '):
                raise ValueError('Wrong Rust toolchain')
            source[arch] = (app, plist, {'package_sha256': digest(package),
                'signed_executable_sha256': digest(app / EXEC), 'metadata': stamp})
        if source['x86_64'][1] != source['arm64'][1]:
            raise ValueError('Source bundle metadata differs; cannot combine safely')
        stage = temp / 'volume'
        stage.mkdir()
        dest = stage / 'MathSaver.app'
        shutil.copytree(source['x86_64'][0], dest)
        # Keep all per-platform notices, and preserve the original common notices.
        # Fail closed if unexpected non-license resources differ.
        for arch in ('x86_64', 'arm64'):
            app = source[arch][0]
            reserved = {EXEC, INFO}
            base = {k: v for k, v in tree_hashes(dest).items()
                    if not Path(k).is_relative_to(LICENSES)
                    and not Path(k).is_relative_to(SIGNATURE) and Path(k) not in reserved}
            other = {k: v for k, v in tree_hashes(app).items()
                     if not Path(k).is_relative_to(LICENSES)
                     and not Path(k).is_relative_to(SIGNATURE) and Path(k) not in reserved}
            if base != other:
                raise ValueError(f'Unexpected architecture-dependent resources: {arch}')
        for arch in ('x86_64', 'arm64'):
            shutil.copytree(source[arch][0] / LICENSES, dest / LICENSES / arch)
        if (dest / SIGNATURE).exists():
            shutil.rmtree(dest / SIGNATURE)
        (dest / EXEC).unlink()
        command('lipo', '-create', source['x86_64'][0] / EXEC,
                source['arm64'][0] / EXEC, '-output', dest / EXEC)
        (dest / EXEC).chmod(0o755)
        for arch in ('x86_64', 'arm64'):
            thin = temp / (arch + '.thin')
            command('lipo', dest / EXEC, '-thin', arch, '-output', thin)
            if digest(thin) != source[arch][2]['signed_executable_sha256']:
                raise ValueError(f'Universal assembly modified {arch} source slice')
        stamp = dict(source_revision=args.revision, version=args.version,
                     target='universal-apple-darwin', architectures=['x86_64', 'arm64'],
                     minimum_macos=source['x86_64'][1]['LSMinimumSystemVersion'],
                     distribution='1.0.0; ad-hoc signed, not notarized',
                     source_run=args.source_run,
                     source_evidence=json.loads(args.source_evidence.read_text()),
                     sources={a: s[2] for a, s in source.items()},
                     pre_sign_binary_sha256=digest(dest / EXEC))
        (dest / INFO).write_text(json.dumps(stamp, indent=2) + '\n')
        (dest / 'Contents/Resources/README.txt').write_text(README)
        (stage / 'README.txt').write_text(README)
        (stage / 'Applications').symlink_to('/Applications')
        command('codesign', '--force', '--sign', '-', '--timestamp=none', dest)
        verify_app(dest, ['x86_64', 'arm64'], args.revision, args.version, native=True)
        args.output.mkdir(parents=True, exist_ok=False)
        dmg = args.output / f'MathSaver-{args.version}-macos-universal.dmg'
        # Avoid hdiutil's combined source-folder/auto-mount conversion path:
        # create and mount an explicit writable image, populate, detach, convert.
        raw = temp / 'uncompressed.dmg'
        capacity_mib = max(64, (sum(p.stat().st_size for p in stage.rglob('*')
            if p.is_file()) + 1024 * 1024 - 1) // (1024 * 1024) + 32)
        command('hdiutil', 'create', '-size', f'{capacity_mib}m', '-fs', 'HFS+',
                '-volname', f'MathSaver {args.version}', '-format', 'UDRW', raw)
        raw_mount = temp / 'raw-mount'
        raw_mount.mkdir()
        try:
            command('hdiutil', 'attach', '-readwrite', '-nobrowse',
                    '-mountpoint', raw_mount, raw)
            if not raw_mount.is_mount():
                raise ValueError('Writable image did not mount')
            command('ditto', dest, raw_mount / 'MathSaver.app')
            shutil.copyfile(stage / 'README.txt', raw_mount / 'README.txt')
            (raw_mount / 'Applications').symlink_to('/Applications')
            mounted = raw_mount / 'MathSaver.app'
            verify_app(mounted, ['x86_64', 'arm64'], args.revision, args.version)
            if tree_hashes(mounted) != tree_hashes(dest):
                raise ValueError('Writable image bundle differs from staging')
        finally:
            if raw_mount.is_mount():
                command('hdiutil', 'detach', raw_mount)
        if raw_mount.is_mount():
            raise ValueError('Writable image still mounted; refusing conversion')
        command('hdiutil', 'convert', raw, '-format', 'UDZO', '-o', dmg)
        manifest = dict(stamp, dmg_sha256=digest(dmg), signed_bundle_files=tree_hashes(dest))
        (args.output / 'MANIFEST.json').write_text(json.dumps(manifest, indent=2) + '\n')
        (args.output / 'SHA256SUMS.txt').write_text(f'{digest(dmg)}  {dmg.name}\n')
        (args.output / 'README.txt').write_text(README)
        print('DMG built:', digest(dmg))


def verify_image(args):
    dmg = args.output / f'MathSaver-{args.version}-macos-universal.dmg'
    m = json.loads((args.output / 'MANIFEST.json').read_text())
    if (m.get('source_revision'), m.get('version'), m.get('dmg_sha256')) != (
            args.revision, args.version, digest(dmg)):
        raise ValueError('DMG integrity or identity mismatch')
    command('hdiutil', 'verify', dmg)
    with tempfile.TemporaryDirectory() as temp:
        temp = Path(temp)
        mount = temp / 'mount'
        mount.mkdir()
        command('hdiutil', 'attach', '-readonly', '-nobrowse', '-mountpoint', mount, dmg)
        try:
            if os.readlink(mount / 'Applications') != '/Applications':
                raise ValueError('Missing Applications link')
            app = mount / 'MathSaver.app'
            verify_app(app, ['x86_64', 'arm64'], args.revision, args.version, native=True)
            if tree_hashes(app) != m['signed_bundle_files']:
                raise ValueError('Mounted bundle differs from signed staging bundle')
            installed = temp / 'Applications' / 'MathSaver.app'
            installed.parent.mkdir()
            command('ditto', app, installed)
            verify_app(installed, ['x86_64', 'arm64'], args.revision, args.version, native=True)
            profile = temp / 'profile'
            profile.mkdir()
            image = args.output / f'capture-{os.uname().machine}.ppm'
            result = subprocess.run([installed / EXEC, '--profile', profile,
                '--curve', 'Christmas tree', '--garland', '--capture-size', '960x540',
                '--capture', image], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                text=True, timeout=120)
            (args.output / f'smoke-{os.uname().machine}.log').write_text(result.stdout)
            header = b'P6\n960 540\n255\n'
            data = image.read_bytes() if image.is_file() else b''
            if (result.returncode or 'metal' not in result.stdout.lower() or
                not data.startswith(header) or len(data) != len(header) + 960 * 540 * 3 or
                sum(v != 0 for v in data[len(header):]) < 1000):
                raise ValueError('Mounted-and-copied bundle Metal smoke failed')
            print('PASS: DMG, copied bundle, native build-info and Metal offscreen on',
                  os.uname().machine, '(hosted only)')
        finally:
            command('hdiutil', 'detach', mount)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('action', choices=['build', 'verify'])
    p.add_argument('--revision', required=True)
    p.add_argument('--version', required=True)
    p.add_argument('--source-run', type=int)
    p.add_argument('--inputs', type=Path)
    p.add_argument('--source-evidence', type=Path)
    p.add_argument('--output', type=Path, required=True)
    args = p.parse_args()
    if not re.fullmatch(r'[0-9a-f]{40}', args.revision) or args.version != '1.0.0':
        p.error('Exact 1.0.0 source identity required')
    if args.action == 'build':
        if not args.inputs or not args.source_run or not args.source_evidence:
            p.error('Source inputs/run/evidence required')
        build(args)
    else:
        verify_image(args)


if __name__ == '__main__':
    main()
