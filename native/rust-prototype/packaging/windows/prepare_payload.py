"""Verify the exact approved static CRT package, then extract only installer payload."""
import argparse
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import re
import struct
import zipfile

VERSION = "1.0.0"
REVISION = "33aa473fb4553f4b6352889c9ab833fbe7c8ae4e"
TARGET = "x86_64-pc-windows-msvc"
RUN_ID = 53005394374
ARTIFACT_ID = 18347197029
OUTER_SHA256 = "1ed40aec326d6f78d06d1a02da8c1ff4b37fa5738c846cf4cfc38615eeaf42de"
PACKAGE_SHA256 = "4f44ebb7646bee2bb05b97b7bfc3cbf4d7c80ad1be0519eb57f57ca23fde50a2"
PACKAGE_NAME = "MathSaver-TEST-x86_64-pc-windows-msvc.zip"
FILES = (
    "math-saver-native.exe", "MathSaver.scr", "BUILD-INFO.json", "LICENSE.txt",
    "README.md", "evidence/windows-imports.txt",
)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def fail_unless(condition, message):
    if not condition:
        raise ValueError(message)

def members(archive):
    """Reject ambiguous or unsafe paths before any extraction."""
    names = {}
    for info in archive.infolist():
        name = info.filename
        path = PurePosixPath(name)
        fail_unless(name and not path.is_absolute() and "\\" not in name
                    and ":" not in name and not any(p in (".", "..") for p in name.split("/"))
                    and name == path.as_posix(), f"Unsafe ZIP entry: {name!r}")
        fail_unless(not info.is_dir() and not info.flag_bits & 1
                    and (info.external_attr >> 16 & 0o170000) != 0o120000,
                    f"Unsupported entry: {name}")
        fail_unless(name.casefold() not in names, f"Duplicate ZIP entry: {name}")
        names[name.casefold()] = name
    fail_unless(archive.testzip() is None, "ZIP CRC check failed")
    return set(names.values())

def pe_x64(binary):
    fail_unless(len(binary) >= 64 and binary[:2] == b"MZ", "Missing PE header")
    pe = struct.unpack_from("<I", binary, 60)[0]
    fail_unless(pe + 26 <= len(binary) and binary[pe:pe+4] == b"PE\0\0"
                and struct.unpack_from("<H", binary, pe+4)[0] == 0x8664
                and struct.unpack_from("<H", binary, pe+24)[0] == 0x20B,
                "Not Windows PE32+ x86_64")

def validate_payload(package):
    with zipfile.ZipFile(io.BytesIO(package)) as z:
        names = members(z)
        fail_unless(set(FILES) <= names and "licenses/THIRD_PARTY.txt" in names
                    and "licenses/ui-fonts/Hack-Regular.txt" in names
                    and "licenses/ui-fonts/UFL.txt" in names,
                    "Missing executable, receipt or license files")
        manifest = json.loads(z.read("BUILD-INFO.json"))
        for key, wanted in {
            "source_revision": REVISION, "version": VERSION, "target": TARGET,
            "crt_mode": "msvc-static", "rustflags": "-C target-feature=+crt-static",
            "direct_vc_runtime_import": False,
            "binary_files": ["math-saver-native.exe", "MathSaver.scr"],
            "pe_import_report": "evidence/windows-imports.txt",
        }.items():
            fail_unless(manifest.get(key) == wanted, f"Manifest mismatch: {key}")
        fail_unless(re.match(r"^rustc 1\.101\.0(?:\s|$)", manifest.get("rustc_version", "")),
                    "Unexpected toolchain")
        exe = z.read("math-saver-native.exe")
        pe_x64(exe)
        fail_unless(z.read("MathSaver.scr") == exe, "EXE/SCR differ")
        fail_unless(sha(exe) == manifest.get("binary_sha256") and len(exe) == manifest.get("binary_bytes"),
                    "Executable hash/size mismatch")
        report = z.read("evidence/windows-imports.txt")
        fail_unless(sha(report) == manifest.get("pe_import_report_sha256"), "Import receipt hash mismatch")
        report_text = report.decode("utf-8-sig")
        fail_unless(re.search(r"(?i)image has the following dependencies", report_text)
                    and not re.search(r"(?i)\b(?:VCRUNTIME|MSVCP|CONCRT|MSVCR)\d+[^.]*\.DLL\b", report_text),
                    "Static CRT import receipt invalid")
        selected = sorted(set(FILES) | {name for name in names if name.startswith("licenses/")})
        return manifest, {name: z.read(name) for name in selected}

def checked_package(data, outer):
    if outer:
        fail_unless(sha(data) == OUTER_SHA256, "Actions artifact SHA256 mismatch")
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            names = members(z)
            fail_unless({PACKAGE_NAME, "package-sha.txt", "signature.txt"} <= names, "Incomplete package artifact")
            package = z.read(PACKAGE_NAME)
            receipt = z.read("package-sha.txt").decode("utf-8-sig")
            fail_unless(re.search(r"(?im)^\s*Hash\s*:\s*([0-9a-f]{64})\s*$", receipt)
                        and PACKAGE_SHA256 in receipt.lower(), "Native archive hash receipt mismatch")
            signature = z.read("signature.txt").decode("utf-8-sig")
            fail_unless(re.search(r"(?im)^\s*Status\s*:\s*NotSigned\s*$", signature),
                        "Native signature receipt is not the expected unsigned TEST")
    else:
        package = data
    fail_unless(sha(package) == PACKAGE_SHA256, "Approved inner package SHA256 mismatch")
    return package

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--artifact", type=Path)
    source.add_argument("--package", type=Path)
    parser.add_argument("--payload", type=Path, required=True)
    args = parser.parse_args()
    package = checked_package((args.artifact or args.package).read_bytes(), bool(args.artifact))
    manifest, files = validate_payload(package)
    args.payload.mkdir(parents=True, exist_ok=False)
    for name, data in files.items():
        dest = args.payload / PurePosixPath(name)
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("xb") as file:
            file.write(data)
    print(json.dumps({"approved_package_sha256": sha(package), "manifest": manifest,
                      "selected_payload_files": len(files)}, indent=2))

if __name__ == "__main__":
    main()
