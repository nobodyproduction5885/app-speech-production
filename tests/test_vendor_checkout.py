"""The pinned preview vendor fixtures must survive Windows Git checkout byte-for-byte."""
from pathlib import Path
import hashlib
import json
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


def git(*args, cwd):
    return subprocess.run(['git', *args], cwd=cwd, capture_output=True,
                          text=True, check=True).stdout.strip()


class VendorCheckoutTests(unittest.TestCase):
    def test_git_checkout_attributes_and_original_vendor_hashes(self):
        provenance = json.loads((ROOT / 'vendor/PROVENANCE.json').read_text(encoding='utf-8'))
        paths = [Path('vendor') / item['path'] for item in provenance['files']]
        paths.extend(p.relative_to(ROOT) for p in (ROOT / 'preview/vendor').rglob('*') if p.is_file())
        for relative in paths:
            with self.subTest(file=relative.as_posix()):
                self.assertEqual(git('-C', str(ROOT), 'check-attr', 'text',
                                     '--', relative.as_posix(), cwd=ROOT),
                                 f'{relative.as_posix()}: text: unset')
        for item in provenance['files']:
            with self.subTest(sha256=item['path']):
                data = (ROOT / 'vendor' / item['path']).read_bytes()
                self.assertEqual(len(data), item['bytes'])
                self.assertEqual(hashlib.sha256(data).hexdigest(), item['sha256'])

    def test_windows_autocrlf_clone_keeps_vendor_bytes(self):
        with tempfile.TemporaryDirectory(prefix='speech-vendor-eol-') as temporary:
            root = Path(temporary)
            source, cloned = root / 'source', root / 'clone'
            source.mkdir()
            fixture = b'const fixture = 1;\nconst exact = true;\n'
            (source / '.gitattributes').write_bytes((ROOT / '.gitattributes').read_bytes())
            paths = [Path('vendor') / 'fixture.js', Path('preview/vendor') / 'fixture.js']
            for relative in paths:
                file = source / relative
                file.parent.mkdir(parents=True)
                file.write_bytes(fixture)
            git('init', '-b', 'test-vendor-eol', cwd=source)
            git('config', 'user.name', 'Vendor Fixture', cwd=source)
            git('config', 'user.email', 'vendor@example.invalid', cwd=source)
            git('add', '.', cwd=source)
            git('commit', '-m', 'Test immutable vendor checkout', cwd=source)
            git('-c', 'core.autocrlf=true', 'clone', str(source), str(cloned), cwd=root)
            for relative in paths:
                with self.subTest(file=relative.as_posix()):
                    self.assertEqual((cloned / relative).read_bytes(), fixture)
                    self.assertEqual(git('check-attr', 'text', '--',
                                         relative.as_posix(), cwd=cloned),
                                     f'{relative.as_posix()}: text: unset')


if __name__ == '__main__':
    unittest.main()
