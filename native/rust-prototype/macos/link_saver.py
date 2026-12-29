#!/usr/bin/env python3
"""Link the optional host bundle using the pinned Rust compiler's reported native link libraries."""
import argparse
from pathlib import Path
import shlex
import subprocess


def native_flags(log):
    lines = [line.split('native-static-libs:', 1)[1].strip() for line in log.splitlines()
             if line.lstrip().startswith('note: native-static-libs:')]
    if not lines:
        raise ValueError('Rust compiler did not report native-static-libs; refusing a guessed link')
    if len(set(lines)) != 1:
        raise ValueError('Inconsistent native-static-libs reports')
    flags = shlex.split(lines[0])
    if not flags:
        raise ValueError('Empty native-static-libs report')
    # Cargo dependencies are locked. Permit only conventional library/framework
    # tokens from rustc, never shell commands, extra source files or response files.
    result = []
    i = 0
    while i < len(flags):
        f = flags[i]
        if f == '-framework' and i+1 < len(flags) and flags[i+1].replace('_','').isalnum():
            result.extend((f, flags[i+1]));i+=2;continue
        if f.startswith('-l') and len(f)>2 and all(c.isalnum() or c in '_+-.:' for c in f[2:]):
            result.append(f);i+=1;continue
        raise ValueError('Unexpected native link flag: ' + f)
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--sdk',required=True)
    parser.add_argument('--arch',choices=('arm64','x86_64'),required=True)
    parser.add_argument('--deployment-target',required=True)
    parser.add_argument('--source',type=Path,required=True)
    parser.add_argument('--library',type=Path,required=True)
    parser.add_argument('--link-log',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    flags=native_flags(args.link_log.read_text())
    subprocess.run(['xcrun','--sdk','macosx','clang','-bundle','-arch',args.arch,'-isysroot',args.sdk,
                    '-mmacosx-version-min='+args.deployment_target,'-fobjc-arc','-O2','-Wall','-Wextra',
                    str(args.source),str(args.library),'-framework','ScreenSaver','-framework','AppKit',
                    '-framework','CoreGraphics','-framework','QuartzCore',*flags,'-o',str(args.output)],check=True)


if __name__ == '__main__':
    main()
