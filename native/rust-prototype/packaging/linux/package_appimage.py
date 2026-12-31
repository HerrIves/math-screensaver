#!/usr/bin/env python3
"""Wrap a verified native Linux x64 package without rebuilding the executable."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import subprocess
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
TOOL_SHA = "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
RUNTIME_SHA = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify_digest(path, sha):
    require(digest(path) == sha, f"Wrong SHA-256: {path.name}")


def package(args):
    verify_digest(args.input, args.sha256)
    verify_digest(args.appimagetool, TOOL_SHA)
    verify_digest(args.runtime, RUNTIME_SHA)
    require(re.fullmatch(r"[a-f0-9]{40}", args.revision), "Full revision required")
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version), "Version required")
    require(not args.output.exists(), "Refusing to overwrite an existing output")
    with tempfile.TemporaryDirectory(prefix="mathsaver-appimage-") as work:
        work = Path(work)
        appdir = work / "MathSaver.AppDir"
        binary = appdir / "usr/bin/math-saver-native"
        docs = appdir / "usr/share/doc/mathsaver"
        binary.parent.mkdir(parents=True)
        docs.mkdir(parents=True)
        with zipfile.ZipFile(args.input) as archive:
            items = archive.infolist()
            names = [item.filename for item in items]
            require(len(names) == len(set(names)), "Duplicate ZIP entries")
            for item in items:
                path = PurePosixPath(item.filename)
                require(not path.is_absolute() and ".." not in path.parts
                        and "\\" not in item.filename
                        and not stat.S_ISLNK(item.external_attr >> 16),
                        "Unsafe ZIP entry")
            manifest = json.loads(archive.read("BUILD-INFO.json"))
            require(manifest["source_revision"] == args.revision, "Wrong revision")
            require(manifest["version"] == args.version, "Wrong version")
            require(manifest["target"] == "x86_64-unknown-linux-gnu", "Wrong target")
            require(manifest["binary_files"] == ["math-saver-native"], "Wrong binary set")
            binary.write_bytes(archive.read("math-saver-native"))
            binary.chmod(0o755)
            require(binary.stat().st_size == manifest["binary_bytes"], "Wrong binary size")
            verify_digest(binary, manifest["binary_sha256"])
            require(any(name.startswith("licenses/") for name in names), "Missing notices")
            for item in items:
                if item.is_dir():
                    continue
                if item.filename in ("LICENSE.txt", "BUILD-INFO.json", "README.md", "Cargo.lock") or item.filename.startswith("licenses/"):
                    target = docs / item.filename
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(archive.read(item))
        stamp = work / "build-info.txt"
        subprocess.run([binary, "--build-info", stamp], check=True)
        require(stamp.read_text() == f"v{args.version} · Build {args.revision[:8]}\nSource revision: {args.revision}.\n", "Executable build stamp mismatch")
        for filename in ("APPIMAGE-RUNTIME-LICENSE.txt", "RUNTIME-SOURCE.md"):
            shutil.copyfile(HERE / filename, docs / filename)
        for filename in ("AppRun", "MathSaver.desktop", "mathsaver.svg"):
            shutil.copyfile(HERE / filename, appdir / filename)
        (appdir / "AppRun").chmod(0o755)
        (appdir / ".DirIcon").symlink_to("mathsaver.svg")
        for name, relative in (
            ("MathSaver.desktop", "usr/share/applications/MathSaver.desktop"),
            ("mathsaver.svg", "usr/share/icons/hicolor/scalable/apps/mathsaver.svg"),
        ):
            target = appdir / relative
            target.parent.mkdir(parents=True)
            shutil.copyfile(HERE / name, target)
        subprocess.run(["desktop-file-validate", appdir / "MathSaver.desktop"], check=True)
        image = work / "MathSaver.AppImage"
        env = dict(os.environ, ARCH="x86_64", VERSION=args.version)
        subprocess.run([args.appimagetool, "--appimage-extract-and-run", "--runtime-file",
                        args.runtime, appdir, image], env=env, check=True)
        shutil.copyfile(image, args.output)
        args.output.chmod(0o755)
        print(f"{digest(args.output)}  {args.output.name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("input", "appimagetool", "runtime", "output"):
        parser.add_argument("--" + name, type=lambda s: Path(s).resolve(), required=True)
    for name in ("sha256", "version", "revision"):
        parser.add_argument("--" + name, required=True)
    package(parser.parse_args())


if __name__ == "__main__":
    main()
