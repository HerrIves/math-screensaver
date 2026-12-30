import json
from pathlib import Path
import plistlib
import stat
import tempfile
import unittest
import zipfile

from package_app import stage, check_zip
from build_stamp import verify_build_stamp


class Stage(unittest.TestCase):
    def test_exact_metadata_permissions_and_current_project_fonts(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            root = base / 'native/rust-prototype'
            (root / 'fonts').mkdir(parents=True)
            (base / 'LICENSE').write_text('project')
            for name in ('Hack-Regular.txt', 'UFL.txt'):
                (root / 'fonts' / name).write_text(name)
            binary = base / 'binary'
            binary.write_bytes((f'fake portable packaging test only v0.2.0 · Build {"a"*8} Source revision: {"a"*40}.').encode())
            crate = base / 'crate'
            crate.mkdir()
            (crate / 'LICENSE').write_text('dependency')
            meta = {'packages': [{'name': 'math-saver-native', 'source': None, 'version': '0.2.0'}, {'name': 'external', 'source': 'registry', 'version': '1.2.3', 'manifest_path': str(crate / 'Cargo.toml'), 'license': 'MIT'}]}
            output = base / 'MathSaver.app'
            args = (binary, output, meta, 'a'*40, 'aarch64-apple-darwin', 'rustc 1.101.0 (test)', '11.0', root)
            stage(*args)
            plist = plistlib.loads((output / 'Contents/Info.plist').read_bytes())
            self.assertEqual(plist['CFBundleShortVersionString'], '0.2.0')
            self.assertEqual(plist['LSMinimumSystemVersion'], '11.0')
            self.assertEqual((output / 'Contents/MacOS/MathSaver').stat().st_mode & 0o777, 0o755)
            res = output / 'Contents/Resources'
            self.assertEqual((res / 'licenses/ui-fonts/UFL.txt').read_text(), 'UFL.txt')
            self.assertEqual((res / 'licenses/external-1.2.3/LICENSE').read_text(), 'dependency')
            self.assertEqual(json.loads((res / 'BUILD-INFO.json').read_text())['source_revision'], 'a'*40)
            with self.assertRaises(ValueError):
                stage(*args)

    def test_build_stamp_rejects_unstamped_dirty_and_wrong_version_or_revision(self):
        rev = 'a' * 40
        label = f'v0.2.0 · Build {rev[:8]}'
        verify_build_stamp(f'{label} Source revision: {rev}.'.encode(), rev, '0.2.0')
        for binary in (b'unstamped', f'{label} Source revision: {rev} (local source changes).'.encode(), f'{label} Source revision: {"b"*40}.'.encode(), f'v0.3.0 · Build {rev[:8]} Source revision: {rev}.'.encode()):
            with self.assertRaises(ValueError):
                verify_build_stamp(binary, rev, '0.2.0')

    def test_reject_unsafe_zip_and_missing_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'app.zip'
            for bad in ('../outside', 'MathSaver.app/../../outside', '/MathSaver.app/abs', 'MathSaver.app/back\\slash'):
                with zipfile.ZipFile(path, 'w') as archive:
                    archive.writestr(bad, b'x')
                with self.assertRaises(ValueError):
                    check_zip(path)
            with zipfile.ZipFile(path, 'w') as archive:
                link = zipfile.ZipInfo('MathSaver.app/link')
                link.create_system = 3
                link.external_attr = (stat.S_IFLNK | 0o777) << 16
                archive.writestr(link, b'/outside')
            with self.assertRaises(ValueError):
                check_zip(path)
            with zipfile.ZipFile(path, 'w') as archive:
                for name in ('Contents/MacOS/MathSaver', 'Contents/Info.plist', 'Contents/Resources/BUILD-INFO.json'):
                    archive.writestr('MathSaver.app/' + name, b'x')
            check_zip(path)
