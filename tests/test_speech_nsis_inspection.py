"""Inert archive/PE safety tests; these do not establish installer acceptance."""
import importlib.util
import lzma
from pathlib import Path
import unittest
import struct
import zlib

SCRIPT = Path(__file__).resolve().parents[1] / 'scripts/inspect_speech_nsis.py'
spec = importlib.util.spec_from_file_location('speech_nsis', SCRIPT)
nsis = importlib.util.module_from_spec(spec)
spec.loader.exec_module(nsis)


def listing(extra=''):
    return 'Path = candidate.exe\nType = Nsis\n\n----------\n' + '\n\n'.join(
        'Path = ' + name + '\nSize = 1024\nFolder = -' for name in nsis.PAYLOAD_NAMES
    ) + '\n\n' + extra


def inert_stream(blocks):
    stream = b''.join(struct.pack('<I', len(block)) + block for block in blocks)
    packed = lzma.compress(stream, format=lzma.FORMAT_RAW, filters=[
        {'id': lzma.FILTER_LZMA1, 'dict_size': 8388608, 'lc': 3, 'lp': 0, 'pb': 2}])
    data = bytes(512) + struct.pack('<I', 0) + nsis.NSIS_MAGIC + struct.pack('<II', len(blocks[0]), 33 + len(packed) + 4)
    data += bytes([93]) + struct.pack('<I', 8388608) + packed
    return data + struct.pack('<I', zlib.crc32(data[512:]))


class NsisInspectionTests(unittest.TestCase):
    def test_bounded_lzma_blocks(self):
        blocks, report = nsis.decode_nsis(inert_stream([b'header', b'opaque payload']))
        self.assertEqual(blocks, [b'header', b'opaque payload'])
        self.assertEqual(report['crc32'], 'PASS')

    def test_altered_crc_refused(self):
        data = inert_stream([b'header', b'opaque payload'])
        with self.assertRaisesRegex(ValueError, 'CRC_MISMATCH'):
            nsis.decode_nsis(data[:-1] + bytes([data[-1] ^ 1]))

    def test_unknown_format_refused(self):
        with self.assertRaisesRegex(ValueError, 'FORMAT_UNSUPPORTED'):
            nsis.decode_nsis(b'not an installer')

    def test_selects_only_four_payloads(self):
        self.assertEqual(nsis.members(listing('Path = $PLUGINSDIR/plugin.dll\nSize = 1')), list(nsis.PAYLOAD_NAMES))

    def test_unsafe_archive_paths(self):
        for path in ('../outside', r'C:\outside', r'\\host\share\outside', 'file:stream', r'a\..\outside'):
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, 'UNSAFE_MEMBER'):
                nsis.members(listing('Path = ' + path))

    def test_ambiguous_payload(self):
        with self.assertRaisesRegex(ValueError, 'AMBIGUOUS_PAYLOAD'):
            nsis.members(listing('Path = sub/nw-speech.exe'))

    def test_duplicate_and_link_members(self):
        for extra, code in [('Path = nw-speech.exe', 'DUPLICATE_MEMBER'), ('Path = link\nSymbolic Link = target', 'LINK_MEMBER')]:
            with self.subTest(extra=extra), self.assertRaisesRegex(ValueError, code):
                nsis.members(listing(extra))

    def test_required_payload_absent(self):
        with self.assertRaisesRegex(ValueError, 'REQUIRED_PAYLOAD_MISSING'):
            nsis.members(listing().replace('Path = nw-speech.exe', 'Path = absent.exe'))

    def test_only_exact_tauri_marker_change(self):
        loose = b'prefix' + nsis.MARKER + b'suffix'
        packaged = b'prefix' + nsis.NSIS_MARKER + b'suffix'
        self.assertEqual(nsis.desktop_match(loose, packaged)['kind'], 'tauri_bundle_marker_UNK_to_NSS')
        with self.assertRaisesRegex(ValueError, 'NON_MARKER_BYTES_CHANGED'):
            nsis.desktop_match(loose, packaged[:-1] + b'X')

    def test_duplicate_marker_refused(self):
        with self.assertRaisesRegex(ValueError, 'MARKER_OR_SIZE_MISMATCH'):
            nsis.desktop_match(nsis.MARKER * 2, nsis.NSIS_MARKER * 2)

    def test_identical_unmarked_desktop_refused(self):
        with self.assertRaisesRegex(ValueError, 'MARKER_MISSING'):
            nsis.desktop_match(nsis.MARKER, nsis.MARKER)


if __name__ == '__main__':
    unittest.main()
