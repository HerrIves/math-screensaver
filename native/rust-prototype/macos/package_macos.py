#!/usr/bin/env python3
"""Stage a local bundle; no installation, signing, network access or system setting changes."""
import argparse
import hashlib
import json
from pathlib import Path
import plistlib
import re
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
RUST = HERE.parent


def digest(path):
    with path.open('rb') as source:
        h = hashlib.sha256()
        for block in iter(lambda: source.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def copy_licenses(metadata, directory, project_license):
    directory.mkdir(parents=True)
    shutil.copyfile(project_license, directory / 'LICENSE.txt')
    notices = []
    for crate in sorted(metadata['packages'], key=lambda p: (p['name'], p['version'])):
        if not crate['source']:
            continue
        root = Path(crate['manifest_path']).parent.resolve()
        prefix = '{}-{}'.format(crate['name'], crate['version'])
        if not re.fullmatch(r'[A-Za-z0-9._+\-]+', prefix):
            raise ValueError('Unsafe package name in metadata')
        notices.append('{}: {}'.format(prefix, crate.get('license') or 'See license file'))
        paths = {p for p in root.iterdir() if p.is_file() and p.name.lower().startswith(('license','copying','notice','copyright'))}
        if crate.get('license_file'):
            paths.add(root / crate['license_file'])
        for sub in ('fonts','licenses'):
            if (root / sub).is_dir():
                paths.update(p for p in (root / sub).rglob('*') if p.is_file() and
                    (p.suffix.lower() in ('.txt','.md') or p.name.lower().startswith(('license','copying','notice'))))
        for p in sorted(paths):
            if not p.is_file():
                continue
            resolved = p.resolve()
            try:
                resolved.relative_to(root)
                rel = p.relative_to(root)
            except ValueError:
                raise ValueError('Package license refers outside its source folder: ' + prefix)
            dest = directory / prefix / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(resolved, dest)
    (directory / 'THIRD_PARTY.txt').write_text('\n'.join(notices) + '\n', encoding='utf-8')


def stage_bundle(kind, binary, output, metadata, revision, target, toolchain, project_license, docs):
    specs = {'app': ('Info-App.plist','MathSaver','.app','APPL'),
             'saver': ('Info-Saver.plist','MathSaverSaver','.saver','BNDL')}
    template, executable, suffix, package_type = specs[kind]
    if not re.fullmatch(r'[0-9a-f]{40}', revision) or output.suffix != suffix:
        raise ValueError('Exact revision and correct bundle extension required')
    if target not in ('aarch64-apple-darwin','x86_64-apple-darwin') or not binary.is_file() or binary.stat().st_size == 0:
        raise ValueError('Mac target and nonempty binary required')
    if output.exists() or output.is_symlink():
        raise FileExistsError('Refusing to overwrite an existing bundle: ' + str(output))
    plist = plistlib.loads((HERE / template).read_bytes())
    if plist['CFBundleExecutable'] != executable or plist['CFBundlePackageType'] != package_type:
        raise ValueError('Incorrect Info.plist template')
    if kind == 'saver' and plist['NSPrincipalClass'] != 'MathSaverView':
        raise ValueError('Missing ScreenSaverView principal class')
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.mathsaver-stage-', dir=output.parent) as tmp:
        bundle = Path(tmp) / output.name
        contents = bundle / 'Contents'
        macos = contents / 'MacOS'
        resources = contents / 'Resources'
        macos.mkdir(parents=True)
        resources.mkdir()
        dest = macos / executable
        shutil.copyfile(binary, dest)
        dest.chmod(0o755)
        shutil.copyfile(HERE / template, contents / 'Info.plist')
        copy_licenses(metadata, resources / 'licenses', project_license)
        shutil.copyfile(docs, resources / 'README.md')
        receipt = dict(source_revision=revision, target=target, rustc_version=toolchain,
                      bundle_kind=kind, executable=executable, pre_sign_binary_sha256=digest(dest),
                      pre_sign_binary_bytes=dest.stat().st_size,
                      note='Staged binary before local code signing; not a notarization or live host acceptance claim.')
        (resources / 'BUILD-INFO.json').write_text(json.dumps(receipt, indent=2)+'\n', encoding='utf-8')
        if output.exists() or output.is_symlink():
            raise FileExistsError('Output appeared during staging')
        bundle.rename(output)
    return receipt


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--kind',choices=('app','saver'),required=True)
    parser.add_argument('--binary',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--metadata',type=Path,required=True)
    parser.add_argument('--revision',required=True)
    parser.add_argument('--target',required=True)
    parser.add_argument('--toolchain',required=True)
    args=parser.parse_args()
    result=stage_bundle(args.kind,args.binary,args.output,json.loads(args.metadata.read_text()),args.revision,args.target,args.toolchain,RUST.parents[1]/'LICENSE',HERE/'README.md')
    print(json.dumps(result,ensure_ascii=False))


if __name__ == '__main__':
    main()
