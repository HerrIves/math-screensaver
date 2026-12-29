"""Portable staging/receipt tests; not an Apple SDK or Mach-O link test."""
import json
from pathlib import Path
import plistlib
import tempfile
import unittest
import package_macos
from link_saver import native_flags


class BundleTest(unittest.TestCase):
    def test_exact_executable_plist_licenses_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); binary=root/'fake-macho'; binary.write_bytes(b'portable staging fixture, not a Mach-O binary')
            license=root/'LICENSE';license.write_text('Project license')
            readme=root/'README';readme.write_text('Local build documentation')
            crate=root/'crate';crate.mkdir();(crate/'Cargo.toml').write_text('fixture');(crate/'LICENSE-MIT').write_text('Dependency license')
            (crate/'fonts').mkdir();(crate/'fonts'/'OFL.txt').write_text('Font license')
            metadata={'packages':[{'source':'registry+fixture','name':'example','version':'1.0.0','manifest_path':str(crate/'Cargo.toml'),'license':'MIT','license_file':None}]}
            for kind,suffix,exe in [('app','.app','MathSaver'),('saver','.saver','MathSaverSaver')]:
                out=root/(kind+suffix)
                receipt=package_macos.stage_bundle(kind,binary,out,metadata,'a'*40,'aarch64-apple-darwin','rustc fixture',license,readme)
                contents=out/'Contents'; plist=plistlib.loads((contents/'Info.plist').read_bytes())
                self.assertEqual(plist['CFBundleExecutable'],exe)
                self.assertEqual(plist['CFBundlePackageType'],'APPL' if kind=='app' else 'BNDL')
                self.assertEqual((contents/'MacOS'/exe).read_bytes(),binary.read_bytes())
                self.assertTrue((contents/'MacOS'/exe).stat().st_mode & 0o111)
                self.assertEqual(json.loads((contents/'Resources/BUILD-INFO.json').read_text()),receipt)
                self.assertTrue((contents/'Resources/licenses/example-1.0.0/fonts/OFL.txt').is_file())
                with self.assertRaises(FileExistsError):package_macos.stage_bundle(kind,binary,out,metadata,'a'*40,'aarch64-apple-darwin','rustc fixture',license,readme)
            self.assertFalse(any(p.name.startswith('.mathsaver-stage') for p in root.iterdir()))
    def test_rejects_non_mac_target_or_invalid_revision(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); binary=root/'b';binary.write_bytes(b'x')
            with self.assertRaises(ValueError):package_macos.stage_bundle('app',binary,root/'a.app',{},'wrong','aarch64-apple-darwin','rustc fixture',binary,binary)
            with self.assertRaises(ValueError):package_macos.stage_bundle('app',binary,root/'a.app',{},'a'*40,'x86_64-unknown-linux-gnu','rustc fixture',binary,binary)
    def test_native_link_flags_are_not_shell_commands(self):
        self.assertEqual(native_flags('note: native-static-libs: -framework Metal -lobjc -lSystem'),['-framework','Metal','-lobjc','-lSystem'])
        for bad in ['note: native-static-libs: -Wl,@/tmp/evil','note: native-static-libs: -framework ../../tmp','note: native-static-libs: -lSystem ; touch /tmp/x','no report']:
            with self.assertRaises(ValueError):native_flags(bad)


if __name__ == '__main__':
    unittest.main()
