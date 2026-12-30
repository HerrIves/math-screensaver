import json
from pathlib import Path
import plistlib
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from package_app import stage, check_zip
from build_stamp import verify_build_stamp


def report_as(payload):
    def run(args, **kwargs):
        assert args[1] == "--build-info"
        Path(args[2]).write_bytes(payload)
        return subprocess.CompletedProcess(args, 0)
    return run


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
            binary.write_bytes(b'fake portable packaging test only')
            crate = base / 'crate'
            crate.mkdir()
            (crate / 'LICENSE').write_text('dependency')
            meta = {'packages': [{'name': 'math-saver-native', 'source': None, 'version': '0.2.0'}, {'name': 'external', 'source': 'registry', 'version': '1.2.3', 'manifest_path': str(crate / 'Cargo.toml'), 'license': 'MIT'}]}
            output = base / 'MathSaver.app'
            args = (binary, output, meta, 'a'*40, 'aarch64-apple-darwin', 'rustc 1.101.0 (test)', '11.0', root)
            expected = f'v0.2.0 · Build {"a"*8}\nSource revision: {"a"*40}.\n'.encode()
            with patch("build_stamp.subprocess.run", side_effect=report_as(expected)):
                stage(*args)
            self.assertEqual((output / 'Contents/MacOS/MathSaver').read_bytes(), binary.read_bytes())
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
        expected = f'{label}\nSource revision: {rev}.\n'.encode()
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / 'binary'
            binary.write_bytes(b'fake')
            with patch("build_stamp.subprocess.run", side_effect=report_as(expected)):
                self.assertEqual(verify_build_stamp(binary, rev, '0.2.0'), b'fake')
            for payload in (b'unstamped', b'unknown', expected + b'extra',
                            f'{label}+local\nSource revision: {rev} (local source changes).\n'.encode(),
                            f'{label}\nSource revision: {"b"*40}.\n'.encode(),
                            f'v0.3.0 · Build {rev[:8]}\nSource revision: {rev}.\n'.encode()):
                with patch("build_stamp.subprocess.run", side_effect=report_as(payload)):
                    with self.assertRaises(ValueError):
                        verify_build_stamp(binary, rev, '0.2.0')
            for err in (subprocess.CalledProcessError(1, ["binary"]),
                        subprocess.TimeoutExpired(["binary"], 30), FileNotFoundError()):
                with patch("build_stamp.subprocess.run", side_effect=err):
                    with self.assertRaises(ValueError):
                        verify_build_stamp(binary, rev, '0.2.0')

            def changed(args, **kwargs):
                report_as(expected)(args, **kwargs)
                binary.write_bytes(b'changed')
            with patch("build_stamp.subprocess.run", side_effect=changed):
                with self.assertRaisesRegex(ValueError, "changed"):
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
