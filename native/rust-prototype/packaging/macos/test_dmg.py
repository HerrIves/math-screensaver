"""Tests for source evidence (no Apple tools required)."""
import hashlib
from pathlib import Path
import tempfile
import unittest
import zipfile

from dmg import verified_zip

TARGET = 'x86_64-apple-darwin'


class SourceEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.package = self.root / f'MathSaver-TEST-{TARGET}.zip'
        with zipfile.ZipFile(self.package, 'w') as z:
            z.writestr('MathSaver.app/Contents/MacOS/MathSaver', b'executable')
            z.writestr('MathSaver.app/Contents/Info.plist', b'plist')
            z.writestr('MathSaver.app/Contents/Resources/BUILD-INFO.json', b'{}')
        self.receipt()
        (self.root / 'SMOKE-STATUS.txt').write_text('PASS: offscreen only; no physical GPU/desktop acceptance\n')
        (self.root / 'smoke.log').write_text('Metal')

    def receipt(self):
        sha = hashlib.sha256(self.package.read_bytes()).hexdigest()
        (self.root / 'SHA256SUMS.txt').write_text(f'{sha}  ./{self.package.name}\n')

    def test_exact_package(self):
        self.assertEqual(verified_zip(self.root, TARGET), self.package)

    def test_changed_package(self):
        with self.package.open('ab') as f:
            f.write(b'changed')
        with self.assertRaisesRegex(ValueError, 'hash mismatch'):
            verified_zip(self.root, TARGET)

    def test_duplicate_checksum(self):
        receipt = self.root / 'SHA256SUMS.txt'
        receipt.write_text(receipt.read_text() * 2)
        with self.assertRaisesRegex(ValueError, 'hash mismatch'):
            verified_zip(self.root, TARGET)

    def test_failed_smoke(self):
        (self.root / 'SMOKE-STATUS.txt').write_text('FAILED')
        with self.assertRaisesRegex(ValueError, 'smoke unsuccessful'):
            verified_zip(self.root, TARGET)

    def test_wrong_backend(self):
        (self.root / 'smoke.log').write_text('Vulkan')
        with self.assertRaisesRegex(ValueError, 'Metal missing'):
            verified_zip(self.root, TARGET)

    def test_unsafe_archive(self):
        with zipfile.ZipFile(self.package, 'a') as z:
            z.writestr('MathSaver.app/../../unexpected', b'oops')
        self.receipt()
        with self.assertRaisesRegex(ValueError, 'Unsafe app archive entry'):
            verified_zip(self.root, TARGET)


if __name__ == '__main__':
    unittest.main()
