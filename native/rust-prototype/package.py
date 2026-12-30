"""Package a locally built native executable; no CI, install, or network access."""
from argparse import ArgumentParser
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess
import zipfile

from build_stamp import verify_build_stamp

HERE = Path(__file__).resolve().parent


def sha(data):
    return hashlib.sha256(data).hexdigest()


def add(archive, name, data, executable=False):
    # Stable archive timestamps and unix permissions; binary hashes are retained.
    info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
    info.create_system = 3
    info.external_attr = (0o100755 if executable else 0o100644) << 16
    info.compress_type = zipfile.ZIP_DEFLATED
    archive.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)


def main():
    parser = ArgumentParser()
    parser.add_argument("--target", required=True, help="Cargo target triple")
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--revision", required=True, help="Exact source commit")
    parser.add_argument("--evidence-dir", type=Path, help="Optional actual offscreen-render PNGs")
    parser.add_argument("--static-crt-import-report", type=Path, help="Owner Windows static CRT PE import inspection receipt")
    args = parser.parse_args()
    binary = args.binary.read_bytes()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
         "--filter-platform", args.target], cwd=HERE
    ))
    local = [p for p in metadata["packages"] if p["name"] == "math-saver-native" and not p["source"]]
    if len(local) != 1:
        parser.error("Cannot establish manifest version")
    package_version = local[0]["version"]
    try:
        verify_build_stamp(binary, args.revision, package_version)
    except ValueError as error:
        parser.error(str(error))
    windows = "windows" in args.target
    names = ["math-saver-native.exe", "MathSaver.scr"] if windows else ["math-saver-native"]
    version = subprocess.check_output(["rustc", "--version"], text=True).strip()
    manifest = {
        "source_revision": args.revision, "version": package_version, "target": args.target,
        "rustc_version": version, "binary_sha256": sha(binary),
        "binary_bytes": len(binary), "binary_files": names,
        "note": "Experimental native parity build, unsigned and not an OS acceptance claim.",
    }
    import_report = None
    if args.static_crt_import_report is not None:
        # Keep normal developer and other platform package behavior unchanged.
        if args.target != "x86_64-pc-windows-msvc" or os.environ.get("RUSTFLAGS") != "-C target-feature=+crt-static":
            parser.error("Static CRT packaging requires the Windows MSVC target and exact tested RUSTFLAGS")
        if not re.fullmatch(r"[0-9a-f]{40}", args.revision):
            parser.error("Static CRT packaging requires an exact source SHA")
        import_report = args.static_crt_import_report.read_bytes()
        imports = import_report.decode("utf-8-sig")
        if not re.search(r"(?i)image has the following dependencies", imports):
            parser.error("Expected dumpbin PE dependency list")
        if re.search(r"(?i)\b(?:VCRUNTIME|MSVCP|CONCRT|MSVCR)\d+[^.]*\.DLL\b", imports):
            parser.error("Static CRT package still imports a Visual C++ runtime DLL")
        manifest.update(crt_mode="msvc-static", rustflags=os.environ["RUSTFLAGS"],
                        direct_vc_runtime_import=False,
                        pe_import_report="evidence/windows-imports.txt",
                        pe_import_report_sha256=sha(import_report))
        manifest["note"] = "Owner TEST static MSVC CRT build; checked direct imports only. Unsigned, not a clean-user-system or physical display acceptance claim."
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.output, "w") as archive:
        for name in names:
            add(archive, name, binary, executable=True)
        for file in ("README.md", "Cargo.lock", "PERFORMANCE-R23-R28.json", "PERFORMANCE-R31-R33.json", "PERFORMANCE-R34-R35.json", "PERFORMANCE-R36.json", "PERFORMANCE-PR20.json", "PERFORMANCE-R37.json", "PERFORMANCE-R38-R41.json", "PERFORMANCE-R42.json", "PERFORMANCE-R43.json", "PERFORMANCE-R44.json", "PERFORMANCE-R44-EXPERIMENTS.json.gz", "PERFORMANCE-R45-INTEGRATION.json", "PERFORMANCE-R45-EXPERIMENTS.json.gz", *(( "Benchmark-Native.ps1", "Benchmark-Gpu.ps1") if windows else ())):
            add(archive, file, (HERE / file).read_bytes())
        add(archive, "LICENSE.txt", (HERE.parents[1] / "LICENSE").read_bytes())
        add(archive, "BUILD-INFO.json", (json.dumps(manifest, indent=2) + "\n").encode())
        notices = ["Bundled UI fonts: Hack Regular (MIT and Bitstream Vera), Ubuntu Light (Ubuntu Font Licence 1.0)"]
        for file in ("Hack-Regular.txt", "UFL.txt"):
            add(archive, f"licenses/ui-fonts/{file}", (HERE / "fonts" / file).read_bytes())
        for crate in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
            if not crate["source"]:
                continue
            folder = Path(crate["manifest_path"]).parent
            prefix = f'{crate["name"]}-{crate["version"]}'
            notices.append(f'{prefix}: {crate.get("license") or "See license file"}')
            candidates = {
                f for f in folder.iterdir() if f.is_file()
                and f.name.lower().startswith(("license", "copying", "notice", "copyright"))
            }
            if crate.get("license_file"):
                p = folder / crate["license_file"]
                if p.is_file():
                    candidates.add(p)
            # App-owned UI font licenses are included above; upstream default fonts are disabled.
            for sub in (("licenses",) if crate["name"] == "epaint" else ("fonts", "licenses")):
                if (folder / sub).is_dir():
                    candidates.update(f for f in (folder / sub).rglob("*")
                                      if f.is_file() and (f.suffix.lower() in (".txt", ".md")
                                                          or f.name.lower().startswith(("license", "copying", "notice"))))
            for file in sorted(candidates):
                try:
                    rel = file.relative_to(folder).as_posix()
                except ValueError:
                    rel = file.name
                add(archive, f"licenses/{prefix}/{rel}", file.read_bytes())
        add(archive, "licenses/THIRD_PARTY.txt", ("\n".join(notices) + "\n").encode())
        if import_report is not None:
            add(archive, manifest["pe_import_report"], import_report)
        if args.evidence_dir:
            for name in ("orbit", "editor", "tree", "follow", "chase"):
                png = args.evidence_dir / f"{name}.png"
                if png.is_file():
                    add(archive, f"evidence/{name}.png", png.read_bytes())
    with zipfile.ZipFile(args.output) as archive:
        assert archive.testzip() is None
        for name in names:
            assert sha(archive.read(name)) == manifest["binary_sha256"]
        if import_report is not None:
            assert sha(archive.read(manifest["pe_import_report"])) == manifest["pe_import_report_sha256"]
    print(json.dumps(manifest, ensure_ascii=False))
    print(f"{args.output}: {args.output.stat().st_size} bytes, SHA-256 {sha(args.output.read_bytes())}")


if __name__ == "__main__":
    main()
