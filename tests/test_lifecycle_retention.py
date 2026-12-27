"""Synthetic verifier tests only; these are not installer or Rust acceptance."""
import copy
from contextlib import closing
import importlib.util
import json
import os
from pathlib import Path
import shutil
import sqlite3
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts/verify_lifecycle_retention.py"
spec = importlib.util.spec_from_file_location("verify_lifecycle_retention", SCRIPT)
retention = importlib.util.module_from_spec(spec)
spec.loader.exec_module(retention)


def write_state(root, state):
    root.mkdir(exist_ok=True)
    with closing(sqlite3.connect(root / "speech.sqlite")) as db, db:
        db.execute("PRAGMA user_version=1")
        db.execute("CREATE TABLE IF NOT EXISTS project(singleton INTEGER PRIMARY KEY, revision INTEGER, data TEXT)")
        db.execute("DELETE FROM project")
        db.execute("INSERT INTO project VALUES(1,?,?)", (state["project"]["revision"], json.dumps(state["project"])))
        for table in retention.TABLES:
            db.execute(f"CREATE TABLE IF NOT EXISTS {table}(id TEXT PRIMARY KEY, data TEXT)")
            db.execute(f"DELETE FROM {table}")
            for row in state[table]:
                db.execute(f"INSERT INTO {table} VALUES(?,?)", (row["id"], json.dumps(row)))
    (root / "project.json").write_text(json.dumps({"schema_version": "speech-workspace/0.1", "project_id": state["project"]["id"],
                                                 "replica_id": state["project"]["replica_id"], "storage_version": 1}))


class RetentionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Keep all fixture bytes as evidence, including failures. The explicit
        # optional parent lets the caller select an authorized external root.
        # A single write probe stops the suite before cases on access denial.
        cls.fixture_root = Path(tempfile.mkdtemp(prefix="sl-", dir=os.environ.get("SPEECH_RETENTION_TEST_ROOT"))).resolve()
        (cls.fixture_root / "synthetic-test-root.txt").write_text("Synthetic verifier fixtures only. No native product execution.\n")

    def setUp(self):
        # Short names keep hashed media paths below legacy Windows API limits.
        self.root = self.fixture_root / str(unittest.defaultTestLoader.getTestCaseNames(type(self)).index(self._testMethodName))
        self.root.mkdir()
        tone = self.root / "synthetic-retention-tone.wav"
        retention.write_tone(tone)
        sha = retention.digest(tone)
        self.media = f"media/sha256/{sha[:2]}/{sha}.wav"
        self.source = {"project": {"id": "project-fixture", "replica_id": "replica-original", "storage_version": 1,
                                   "revision": 3, "title": "Fixture", "language": "en-US", "created_at": "test", "updated_at": "test"},
                       "speakers": [], "profiles": [],
                       "lines": [{"id": "line-fixture", "current_revision_id": "revision-fixture", "selected_take_id": "take-fixture"}],
                       "line_revisions": [{"id": "revision-fixture", "text": retention.TEXT, "prepared_text": retention.TEXT}],
                       "takes": [{"id": "take-fixture", "line_id": "line-fixture", "line_revision_id": "revision-fixture", "origin": "recording",
                                  "audio": {"relative_path": self.media, "sha256": sha, "bytes": tone.stat().st_size}}],
                       "reviews": [], "jobs": [], "exports": []}
        self.restored = copy.deepcopy(self.source)
        self.restored["project"].update(replica_id="replica-restored", revision=4, updated_at="restore-test")
        for name, state in (("project", self.source), ("backup", self.source), ("restored", self.restored)):
            folder = self.root / name
            write_state(folder, state)
            (folder / self.media).parent.mkdir(parents=True)
            shutil.copy2(tone, folder / self.media)
        self.refresh_manifest()

    def refresh_manifest(self):
        backup = self.root / "backup"
        manifest = {"schema_version": "speech-backup/0.1", "project_id": self.source["project"]["id"],
                    "revision": self.source["project"]["revision"], "created_at": "test",
                    "files": [row for row in retention.inventory(backup) if row["path"] != "speech-backup.json"]}
        (backup / "speech-backup.json").write_text(json.dumps(manifest))

    def test_complete_fixture_is_read_only_and_scoped(self):
        before = retention.inventory(self.root)
        result = retention.verify(self.root)
        self.assertEqual(result["status"], "PASS")
        self.assertEqual(result["review_history_transform"], "NOT_EXERCISED")
        self.assertEqual(result["human_listening"], "NOT_RUN")
        self.assertEqual(before, retention.inventory(self.root))

    def test_missing_backup_rejected(self):
        (self.root / "backup" / "speech-backup.json").unlink()
        with self.assertRaises(FileNotFoundError):
            retention.verify(self.root)

    def test_empty_backup_rejected(self):
        path = self.root / "backup" / "speech-backup.json"
        manifest = json.loads(path.read_text())
        manifest["files"] = []
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "INVENTORY_REQUIRED"):
            retention.verify(self.root)

    def test_changed_backup_media_rejected(self):
        with (self.root / "backup" / self.media).open("ab") as stream:
            stream.write(b"changed")
        with self.assertRaisesRegex(ValueError, "BACKUP_BYTES_OR_INVENTORY_CHANGED"):
            retention.verify(self.root)

    def test_missing_backup_member_rejected(self):
        (self.root / "backup" / self.media).unlink()
        with self.assertRaisesRegex(ValueError, "BACKUP_BYTES_OR_INVENTORY_CHANGED"):
            retention.verify(self.root)

    def test_unlisted_backup_file_rejected(self):
        (self.root / "backup" / "unlisted.txt").write_text("not part of backup")
        with self.assertRaisesRegex(ValueError, "BACKUP_BYTES_OR_INVENTORY_CHANGED"):
            retention.verify(self.root)

    def test_duplicate_backup_member_rejected(self):
        path = self.root / "backup" / "speech-backup.json"
        manifest = json.loads(path.read_text())
        manifest["files"].append(manifest["files"][0])
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "DUPLICATE_BACKUP_MEMBER"):
            retention.verify(self.root)

    def test_backup_path_traversal_rejected(self):
        path = self.root / "backup" / "speech-backup.json"
        manifest = json.loads(path.read_text())
        manifest["files"][0]["path"] = "../outside.wav"
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "BACKUP_PATH"):
            retention.verify(self.root)

    def test_undeclared_backup_directory_rejected(self):
        (self.root / "backup" / "empty").mkdir()
        with self.assertRaisesRegex(ValueError, "UNDECLARED_BACKUP_DIRECTORY"):
            retention.verify(self.root)

    def test_changed_restore_selection_rejected(self):
        self.restored["lines"][0]["selected_take_id"] = "different"
        write_state(self.root / "restored", self.restored)
        with self.assertRaisesRegex(ValueError, "RESTORED_SEMANTICS_CHANGED"):
            retention.verify(self.root)

    def test_restore_must_have_new_replica(self):
        self.restored["project"]["replica_id"] = self.source["project"]["replica_id"]
        write_state(self.root / "restored", self.restored)
        with self.assertRaisesRegex(ValueError, "REPLICA_NOT_NEW"):
            retention.verify(self.root)

    def test_changed_restore_media_rejected(self):
        with (self.root / "restored" / self.media).open("ab") as stream:
            stream.write(b"changed")
        with self.assertRaisesRegex(ValueError, "MEDIA_CHANGED"):
            retention.verify(self.root)

    def test_writer_sidecar_rejected(self):
        (self.root / "project" / "speech.sqlite-wal").write_bytes(b"active")
        with self.assertRaisesRegex(ValueError, "CLOSED_CHECKPOINTED"):
            retention.verify(self.root)

    def test_closed_inspect_zero_wal_and_shm_preserved(self):
        (self.root / "restored" / "speech.sqlite-wal").write_bytes(b"")
        (self.root / "restored" / "speech.sqlite-shm").write_bytes(bytes(32768))
        before = retention.inventory(self.root)
        self.assertEqual(retention.verify(self.root)["status"], "PASS")
        self.assertEqual(before, retention.inventory(self.root))

    def test_orphan_shm_rejected(self):
        (self.root / "restored" / "speech.sqlite-shm").write_bytes(bytes(32768))
        with self.assertRaisesRegex(ValueError, "CLOSED_CHECKPOINTED"):
            retention.verify(self.root)

    def test_review_attestation_cannot_be_fabricated(self):
        self.source["reviews"] = [{"id": "invented", "basis": "owner_attested", "decision": "approve"}]
        write_state(self.root / "project", self.source)
        write_state(self.root / "backup", self.source)
        self.refresh_manifest()
        with self.assertRaisesRegex(ValueError, "NO_EXECUTION_OR_ATTESTATION_ALLOWED"):
            retention.verify(self.root)

    def test_tone_cannot_overwrite_existing_file(self):
        with self.assertRaisesRegex(ValueError, "NEW_TONE_PATH_REQUIRED"):
            retention.write_tone(self.root / "synthetic-retention-tone.wav")


if __name__ == "__main__":
    unittest.main()
