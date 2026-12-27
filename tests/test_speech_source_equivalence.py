"""Synthetic Git objects and receipts only; no product/build/installer execution."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / 'scripts/verify_speech_source_equivalence.py'
spec = importlib.util.spec_from_file_location('speech_source_equivalence', SCRIPT)
equivalence = importlib.util.module_from_spec(spec)
spec.loader.exec_module(equivalence)
REPOSITORY = r'C:\synthetic\speech'


def fixture(files):
    entries = {name: ('100644', equivalence.git_object_hash('blob', content)) for name, content in files.items()}
    tree = equivalence.reconstruct_tree(entries)
    commit = f'tree {tree}\nauthor Fixture <fixture@example.invalid> 1 +0000\ncommitter Fixture <fixture@example.invalid> 1 +0000\n\nSynthetic only\n'
    head = equivalence.git_object_hash('commit', commit.encode())
    listing = ''.join(f'{mode} blob {oid}\t{name}\0' for name, (mode, oid) in sorted(entries.items()))
    snapshot = equivalence.verified_snapshot(commit, listing, head)
    return snapshot, commit, listing


def receipt(output, arguments):
    return {'Succeeded': True, 'ExitCode': 0, 'TimedOut': False, 'OutputCaptureIncomplete': False,
            'Arguments': arguments, 'FilePath': r'C:\Git\cmd\git.exe', 'WorkingDirectory': REPOSITORY,
            'StandardOutput': output, 'StandardError': ''}


class SpeechSourceEquivalenceTests(unittest.TestCase):
    def setUp(self):
        self.files = {'Cargo.lock': b'exact-lock', 'scripts/Start-Local.ps1': b'package-stages',
                      'src/App.tsx': b'ui', 'src/generated/wire.ts': b'contract',
                      'src-tauri/tauri.conf.json': b'nsis', 'src-tauri/icons/icon.ico': b'icon',
                      'scripts/Invoke-SpeechInstallerLifecycle.ps1': b'procedure'}
        self.built, self.commit, self.listing = fixture(self.files)

    def compare(self, changed):
        target, _, _ = fixture(changed)
        with patch.object(equivalence, 'REVIEWED_BUILT_HEAD', self.built['head']):
            return equivalence.compare_snapshots(self.built, target)

    def test_identical_complete_tree(self):
        self.assertEqual(self.compare(self.files)['status'], 'PASS')

    def test_known_qualification_change_preserves_original_provenance(self):
        files = {**self.files, 'scripts/Invoke-SpeechInstallerLifecycle.ps1': b'new procedure',
                 'scripts/inspect_speech_rollback.py': b'new static inspector'}
        result = self.compare(files)
        self.assertEqual(result['status'], 'PASS')
        self.assertEqual(len(result['changes']), 2)
        self.assertEqual(result['package_provenance_head'], self.built['head'])
        self.assertNotEqual(result['target_source']['head'], self.built['head'])
        self.assertEqual(result['installer_execution'], 'NOT_RUN')

    def test_nsis_config_change_requires_new_candidate(self):
        result = self.compare({**self.files, 'src-tauri/tauri.conf.json': b'new hook'})
        self.assertEqual(result['status'], 'FAIL')
        self.assertEqual(result['disallowed_paths'], ['src-tauri/tauri.conf.json'])

    def test_each_package_input_change_is_rejected(self):
        for path in ('Cargo.lock', 'scripts/Start-Local.ps1', 'src/App.tsx', 'src/generated/wire.ts', 'src-tauri/icons/icon.ico'):
            with self.subTest(path=path):
                self.assertEqual(self.compare({**self.files, path: b'changed'})['status'], 'FAIL')

    def test_new_config_hook_and_unknown_qualification_are_rejected(self):
        for path in ('.cargo/config.toml', 'src-tauri/nsis/hooks.nsh', 'scripts/new-qualification.py', 'tests/new-test.py'):
            with self.subTest(path=path):
                self.assertEqual(self.compare({**self.files, path: b'added'})['status'], 'FAIL')

    def test_deleted_asset_is_rejected(self):
        files = dict(self.files)
        del files['src-tauri/icons/icon.ico']
        self.assertEqual(self.compare(files)['status'], 'FAIL')

    def test_unreviewed_baseline_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'UNREVIEWED_PACKAGE_BASELINE'):
            equivalence.compare_snapshots(self.built, self.built)

    def test_commit_stdout_mutation_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'COMMIT_CONTENT_SHA_MISMATCH'):
            equivalence.verified_snapshot(self.commit + '\n', self.listing, self.built['head'])

    def test_toolkit_trimmed_final_lf_requires_exact_commit_sha(self):
        result = equivalence.verified_snapshot(self.commit[:-1], self.listing, self.built['head'])
        self.assertEqual(result['tree'], self.built['tree'])
        self.assertEqual(result['commit_transport'], 'TOOLKIT_0_7_0_FINAL_LF_RECONSTRUCTED_AND_SHA_VERIFIED')
        self.assertEqual(self.built['commit_transport'], 'EXACT_UTF8')

    def test_trimmed_lf_does_not_hide_other_commit_mutations(self):
        changed = self.commit[:-1].replace('Synthetic only', 'Different message')
        with self.assertRaisesRegex(ValueError, 'COMMIT_CONTENT_SHA_MISMATCH'):
            equivalence.verified_snapshot(changed, self.listing, self.built['head'])

    def test_interior_line_endings_are_never_normalized(self):
        with self.assertRaisesRegex(ValueError, 'COMMIT_CONTENT_SHA_MISMATCH'):
            equivalence.verified_snapshot(self.commit.replace('\n', '\r\n').rstrip('\r\n'), self.listing, self.built['head'])

    def test_multiple_trimmed_blank_lines_are_not_guessed(self):
        original = self.commit + '\n'
        head = equivalence.git_object_hash('commit', original.encode())
        with self.assertRaisesRegex(ValueError, 'COMMIT_CONTENT_SHA_MISMATCH'):
            equivalence.verified_snapshot(original.rstrip('\n'), self.listing, head)

    def test_omitted_listing_record_is_rejected(self):
        omitted = '\0'.join(self.listing.split('\0')[1:])
        with self.assertRaisesRegex(ValueError, 'COMPLETE_TREE_SHA_MISMATCH'):
            equivalence.verified_snapshot(self.commit, omitted, self.built['head'])

    def test_listing_blob_mutation_is_rejected(self):
        changed = self.listing.replace(self.built['entries']['Cargo.lock'][1], '0' * 40)
        with self.assertRaisesRegex(ValueError, 'COMPLETE_TREE_SHA_MISMATCH'):
            equivalence.verified_snapshot(self.commit, changed, self.built['head'])

    def test_no_nul_terminator_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'TREE_NUL_TERMINATOR_REQUIRED'):
            equivalence.parse_tree(self.listing[:-1])

    def test_executable_symlink_and_submodule_modes_are_rejected(self):
        for mode, kind in (('100755', 'blob'), ('120000', 'blob'), ('160000', 'commit')):
            with self.subTest(mode=mode), self.assertRaisesRegex(ValueError, 'TREE_REGULAR_FILE_REQUIRED'):
                equivalence.parse_tree(f'{mode} {kind} {"1" * 40}\tfile\0')

    def test_duplicate_case_alias_and_unsafe_paths_are_rejected(self):
        record = lambda path: f'100644 blob {"1" * 40}\t{path}\0'
        for paths in (['a', 'a'], ['a', 'A'], ['dir/a', 'DIR/b'], ['../a'], ['a//b'], ['a\\b'], ['a:stream'], ['/a'], ['a.']):
            with self.subTest(paths=paths), self.assertRaises(ValueError):
                equivalence.parse_tree(''.join(record(path) for path in paths))

    def test_file_directory_collision_is_rejected(self):
        with self.assertRaisesRegex(ValueError, 'TREE_FILE_DIRECTORY_COLLISION'):
            equivalence.reconstruct_tree({'a': ('100644', '0' * 40), 'a/b': ('100644', '0' * 40)})

    def test_git_directory_sorting_is_not_plain_filename_sorting(self):
        entries = {'a/file': ('100644', '1' * 40), 'a.c': ('100644', '2' * 40), 'a0': ('100644', '3' * 40)}
        nested = equivalence.git_object_hash('tree', b'100644 file\0' + bytes.fromhex('1' * 40))
        raw = (b'100644 a.c\0' + bytes.fromhex('2' * 40) + b'40000 a\0' + bytes.fromhex(nested) + b'100644 a0\0' + bytes.fromhex('3' * 40))
        self.assertEqual(equivalence.reconstruct_tree(entries), equivalence.git_object_hash('tree', raw))

    def test_valid_receipts_are_verified_without_running_commands(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for label in ('built', 'target'):
                for kind, output in (('commit', self.commit), ('tree', self.listing)):
                    item = receipt(output, equivalence.command_arguments(kind, self.built['head']))
                    (root / f'{label}-{kind}-command.json').write_text(json.dumps(item), encoding='utf-8')
            with patch.object(equivalence, 'REVIEWED_BUILT_HEAD', self.built['head']):
                result = equivalence.verify_receipts(root, REPOSITORY, self.built['head'], self.built['head'])
            self.assertEqual(result['status'], 'PASS')
            self.assertEqual(len(result['command_receipts']), 4)

    def test_failed_incomplete_or_misdirected_command_receipts_are_rejected(self):
        arguments = equivalence.command_arguments('commit', self.built['head'])
        changes = [{'Succeeded': False}, {'ExitCode': 1}, {'ExitCode': False}, {'TimedOut': True},
                   {'OutputCaptureIncomplete': True}, {'WorkingDirectory': r'C:\other'},
                   {'FilePath': r'C:\fake.exe'}, {'Arguments': ['show']}, {'StandardError': 'warning'}]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'receipt.json'
            for changed in changes:
                with self.subTest(changed=changed):
                    path.write_text(json.dumps({**receipt(self.commit, arguments), **changed}), encoding='utf-8')
                    with self.assertRaises(ValueError):
                        equivalence.receipt_output(path, REPOSITORY, arguments)


if __name__ == '__main__':
    unittest.main()
