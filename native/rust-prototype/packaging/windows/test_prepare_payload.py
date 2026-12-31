import io
import json
import struct
import unittest
from unittest.mock import patch
import zipfile

import prepare_payload as p

def archive(files):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as z:
        for name, value in files.items():
            z.writestr(name, value)
    return out.getvalue()

def files():
    exe = bytearray(256)
    exe[:2] = b"MZ"
    struct.pack_into("<I", exe, 60, 128)
    exe[128:132] = b"PE\0\0"
    struct.pack_into("<H", exe, 132, 0x8664)
    struct.pack_into("<H", exe, 152, 0x20B)
    exe = bytes(exe)
    report = b"Image has the following dependencies:\nKERNEL32.dll\n"
    manifest = {
        "source_revision": p.REVISION, "version": p.VERSION, "target": p.TARGET,
        "crt_mode": "msvc-static", "rustflags": "-C target-feature=+crt-static",
        "direct_vc_runtime_import": False,
        "binary_files": ["math-saver-native.exe", "MathSaver.scr"],
        "binary_sha256": p.sha(exe), "binary_bytes": len(exe),
        "pe_import_report": "evidence/windows-imports.txt",
        "pe_import_report_sha256": p.sha(report), "rustc_version": "rustc 1.101.0 (fixture)",
    }
    return {
        "math-saver-native.exe": exe, "MathSaver.scr": exe,
        "BUILD-INFO.json": json.dumps(manifest), "LICENSE.txt": b"license fixture",
        "README.md": b"readme", "evidence/windows-imports.txt": report,
        "licenses/THIRD_PARTY.txt": b"third party",
        "licenses/ui-fonts/Hack-Regular.txt": b"font license",
        "licenses/ui-fonts/UFL.txt": b"font license",
        "evidence/tree.png": b"not installed",
    }

class PackageTests(unittest.TestCase):
    def assert_rejected(self, edit, pattern):
        f = files()
        edit(f)
        with self.assertRaisesRegex(ValueError, pattern):
            p.validate_payload(archive(f))

    def test_exact_payload_and_no_unnecessary_evidence(self):
        manifest, payload = p.validate_payload(archive(files()))
        self.assertEqual(p.REVISION, manifest["source_revision"])
        self.assertIn("MathSaver.scr", payload)
        self.assertNotIn("evidence/tree.png", payload)

    def test_revision_and_version(self):
        for key in ("source_revision", "version", "target", "crt_mode", "rustflags"):
            def edit(f):
                m = json.loads(f["BUILD-INFO.json"])
                m[key] = "wrong"
                f["BUILD-INFO.json"] = json.dumps(m)
            self.assert_rejected(edit, key)

    def test_binary_mismatch(self):
        self.assert_rejected(lambda f: f.__setitem__("MathSaver.scr", b"wrong"), "EXE/SCR")
        def edit(f):
            f["math-saver-native.exe"] = f["MathSaver.scr"] = f["MathSaver.scr"] + b"x"
        self.assert_rejected(edit, "hash/size")

    def test_wrong_architecture_even_with_updated_binary_hash(self):
        def edit(f):
            exe = bytearray(f["MathSaver.scr"])
            struct.pack_into("<H", exe, 132, 0x14C)
            f["math-saver-native.exe"] = f["MathSaver.scr"] = exe
            m = json.loads(f["BUILD-INFO.json"])
            m["binary_sha256"] = p.sha(exe)
            f["BUILD-INFO.json"] = json.dumps(m)
        self.assert_rejected(edit, "x86_64")

    def test_crt_import_even_with_updated_report_hash(self):
        def edit(f):
            f["evidence/windows-imports.txt"] += b"VCRUNTIME140.dll\n"
            m = json.loads(f["BUILD-INFO.json"])
            m["pe_import_report_sha256"] = p.sha(f["evidence/windows-imports.txt"])
            f["BUILD-INFO.json"] = json.dumps(m)
        self.assert_rejected(edit, "import receipt invalid")

    def test_path_escape_and_case_collision(self):
        self.assert_rejected(lambda f: f.__setitem__("../owned", b""), "Unsafe")
        self.assert_rejected(lambda f: f.__setitem__("mathSaver.scr", b""), "Duplicate")
        self.assert_rejected(lambda f: f.__setitem__("C:/foreign", b""), "Unsafe")
        self.assert_rejected(lambda f: f.__setitem__("licenses/../foreign", b""), "Unsafe")

    def test_missing_license(self):
        self.assert_rejected(lambda f: f.pop("licenses/ui-fonts/UFL.txt"), "license files")

    def test_pinned_inner_and_outer_bytes(self):
        package = archive(files())
        outer = archive({
            p.PACKAGE_NAME: package,
            "package-sha.txt": f"Hash : {p.sha(package)}\n",
            "signature.txt": "Status : NotSigned\n",
        })
        with patch.object(p, "PACKAGE_SHA256", p.sha(package)), patch.object(p, "OUTER_SHA256", p.sha(outer)):
            self.assertEqual(p.checked_package(outer, True), package)
            self.assertEqual(p.checked_package(package, False), package)
            with self.assertRaisesRegex(ValueError, "artifact SHA256"):
                p.checked_package(outer + b"x", True)
            with self.assertRaisesRegex(ValueError, "inner package SHA256"):
                p.checked_package(package + b"x", False)

if __name__ == "__main__":
    unittest.main()
