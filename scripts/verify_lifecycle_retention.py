"""Independent, read-only verification of the lifecycle script's synthetic fixture.

Rust/CLI remains the backup and restore authority. This inspector does not repair
projects, copy databases, launch commands, or create review attestations.
"""
from __future__ import annotations

import argparse
from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import sqlite3
import stat
import struct
import wave

TEXT = "Installer retention fixture: preserve this original text and selected tone."
TABLES = ("speakers", "profiles", "lines", "line_revisions", "takes", "reviews", "jobs", "exports")


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def canonical_hash(value: object) -> str:
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()).hexdigest()


def no_links(path: Path) -> None:
    for part in (path, *path.parents):
        info = part.lstat()
        require(not stat.S_ISLNK(info.st_mode) and not getattr(info, "st_file_attributes", 0) & 0x400,
                "RETENTION_REPARSE_DENIED")


def read_json(path: Path) -> dict:
    no_links(path)
    require(path.stat().st_size <= 8 * 1024 * 1024, "RETENTION_JSON_TOO_LARGE")

    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, "RETENTION_DUPLICATE_JSON_KEY")
            result[key] = value
        return result

    return json.loads(path.read_text(encoding="utf-8-sig"), object_pairs_hook=unique)


def inventory(root: Path) -> list[dict]:
    no_links(root)
    require(root.is_dir(), "RETENTION_DIRECTORY_REQUIRED")
    files = []
    pending = [root]
    while pending:
        directory = pending.pop()
        for path in sorted(directory.iterdir()):
            no_links(path)
            if path.is_dir():
                pending.append(path)
            else:
                require(path.is_file(), "RETENTION_REGULAR_FILE_REQUIRED")
                require(path.stat().st_size <= 512 * 1024 * 1024, "RETENTION_FILE_TOO_LARGE")
                files.append({"path": path.relative_to(root).as_posix(), "bytes": path.stat().st_size, "sha256": digest(path)})
            require(len(files) + len(pending) <= 10002, "RETENTION_INVENTORY_BOUND")
    return sorted(files, key=lambda row: row["path"])


def state(root: Path) -> dict:
    no_links(root / "speech.sqlite")
    wal = root / "speech.sqlite-wal"
    shm = root / "speech.sqlite-shm"
    journal = root / "speech.sqlite-journal"
    for sidecar in (wal, shm, journal):
        if sidecar.exists():
            no_links(sidecar)
    require(not journal.exists() and (not wal.exists() or wal.stat().st_size == 0)
            and (not shm.exists() or wal.exists()), "RETENTION_CLOSED_CHECKPOINTED_PROJECT_REQUIRED")
    # A completed Rust read-only inspect may retain SHM plus a truncated zero-byte
    # WAL. There are no WAL frames to ignore. Preserve these files; never checkpoint
    # or delete them. A nonempty WAL, orphan SHM or rollback journal fails closed.
    # immutable is only used for this closed, fully checkpointed fixture.
    # It prevents this independent reader from creating SQLite WAL/SHM files.
    with closing(sqlite3.connect((root / "speech.sqlite").as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        db.execute("PRAGMA trusted_schema=OFF")
        require(db.execute("PRAGMA quick_check").fetchone() == ("ok",), "RETENTION_SQLITE_INTEGRITY")
        require(db.execute("PRAGMA user_version").fetchone() == (1,), "RETENTION_STORAGE_VERSION")
        revision, raw = db.execute("SELECT revision,data FROM project WHERE singleton=1").fetchone()
        project = json.loads(raw)
        require(project["revision"] == revision, "RETENTION_REVISION_MISMATCH")
        result = {"project": project}
        for table in TABLES:
            result[table] = [json.loads(row[0]) for row in db.execute(f"SELECT data FROM {table} ORDER BY rowid")]
    marker = read_json(root / "project.json")
    require(marker == {"schema_version": "speech-workspace/0.1", "project_id": project["id"],
                       "replica_id": project["replica_id"], "storage_version": 1}, "RETENTION_MARKER_MISMATCH")
    return result


def verify_backup(root: Path) -> tuple[dict, list[dict]]:
    manifest = read_json(root / "speech-backup.json")
    require(manifest.get("schema_version") == "speech-backup/0.1", "RETENTION_BACKUP_SCHEMA")
    rows = manifest.get("files")
    require(isinstance(rows, list) and 2 <= len(rows) <= 10002, "RETENTION_BACKUP_INVENTORY_REQUIRED")
    expected = {}
    for row in rows:
        name = row["path"]
        require(isinstance(name, str) and "\\" not in name and not PurePosixPath(name).is_absolute()
                and all(part not in ("", ".", "..") for part in name.split("/")), "RETENTION_BACKUP_PATH")
        media_match = re.fullmatch(r"media/sha256/([0-9a-f]{2})/([0-9a-f]{64})\.wav", name)
        require(name in ("project.json", "speech.sqlite") or (media_match and media_match[1] == media_match[2][:2]),
                "RETENTION_BACKUP_MEMBER")
        require(name.casefold() not in expected, "RETENTION_DUPLICATE_BACKUP_MEMBER")
        expected[name.casefold()] = row
    require("project.json" in expected and "speech.sqlite" in expected, "RETENTION_BACKUP_REQUIRED_MEMBER")
    actual = inventory(root)
    actual_members = {row["path"].casefold(): row for row in actual if row["path"] != "speech-backup.json"}
    require(actual_members == expected, "RETENTION_BACKUP_BYTES_OR_INVENTORY_CHANGED")
    # The Rust backup contract also rejects empty, undeclared directories.
    names = {row["path"] for row in rows}
    for path in root.rglob("*"):
        if path.is_dir():
            prefix = path.relative_to(root).as_posix() + "/"
            require(any(name.startswith(prefix) for name in names), "RETENTION_UNDECLARED_BACKUP_DIRECTORY")
    with (root / "speech.sqlite").open("rb") as stream:
        header = stream.read(20)
    require(header[:16] == b"SQLite format 3\0" and header[18:20] == b"\x01\x01", "RETENTION_BACKUP_NOT_CHECKPOINTED")
    snapshot = state(root)
    require(snapshot["project"]["id"] == manifest["project_id"] and
            snapshot["project"]["revision"] == manifest["revision"], "RETENTION_BACKUP_STATE_MISMATCH")
    required = {"project.json", "speech.sqlite"} | {take["audio"]["relative_path"] for take in snapshot["takes"]}
    require(names == required, "RETENTION_BACKUP_MEDIA_INVENTORY")
    return snapshot, actual


def verify(run: Path) -> dict:
    require(run.is_absolute(), "RETENTION_ABSOLUTE_ROOT_REQUIRED")
    no_links(run)
    source_root, backup_root, restored_root = (run / name for name in ("project", "backup", "restored"))
    before = {name: inventory(run / name) for name in ("project", "backup", "restored")}
    source = state(source_root)
    backup, backup_files = verify_backup(backup_root)
    restored = state(restored_root)
    require(source == backup, "RETENTION_SOURCE_BACKUP_STATE_CHANGED")
    require(len(source["lines"]) == len(source["line_revisions"]) == len(source["takes"]) == 1,
            "RETENTION_SYNTHETIC_FIXTURE_REQUIRED")
    require(source["line_revisions"][0]["text"] == TEXT and source["line_revisions"][0]["prepared_text"] == TEXT,
            "RETENTION_ORIGINAL_TEXT_CHANGED")
    require(source["lines"][0]["selected_take_id"] == source["takes"][0]["id"], "RETENTION_SELECTION_CHANGED")
    require(source["takes"][0]["line_id"] == source["lines"][0]["id"] and
            source["takes"][0]["line_revision_id"] == source["lines"][0]["current_revision_id"] == source["line_revisions"][0]["id"],
            "RETENTION_TAKE_RELATIONSHIP_CHANGED")
    require(source["takes"][0]["origin"] == "recording" and not source["profiles"] and not source["jobs"]
            and not source["reviews"], "RETENTION_NO_EXECUTION_OR_ATTESTATION_ALLOWED")
    expected = copy.deepcopy(source)
    require(source["project"]["replica_id"] != restored["project"]["replica_id"], "RETENTION_REPLICA_NOT_NEW")
    expected["project"]["replica_id"] = restored["project"]["replica_id"]
    expected["project"]["revision"] += 1
    expected["project"]["updated_at"] = restored["project"]["updated_at"]
    require(restored == expected, "RETENTION_RESTORED_SEMANTICS_CHANGED")
    audio = source["takes"][0]["audio"]
    tone = run / "synthetic-retention-tone.wav"
    require(digest(tone) == audio["sha256"], "RETENTION_ORIGINAL_TONE_CHANGED")
    for root in (source_root, backup_root, restored_root):
        member = root / audio["relative_path"]
        no_links(member)
        require(digest(member) == audio["sha256"] and member.stat().st_size == audio["bytes"], "RETENTION_MEDIA_CHANGED")
        with wave.open(str(member), "rb") as wav:
            require((wav.getnchannels(), wav.getsampwidth(), wav.getframerate(), wav.getnframes()) == (1, 2, 48000, 24000),
                    "RETENTION_PCM_CHANGED")
    after = {name: inventory(run / name) for name in ("project", "backup", "restored")}
    require(before == after, "RETENTION_INSPECTION_MUTATED_FILES")
    return {"schema_version": "speech-lifecycle-retention/1", "status": "PASS",
            "scope": "Synthetic CLI project backup and independently inspected restore; no installer or human acceptance.",
            "project_id": source["project"]["id"], "source_replica_id": source["project"]["replica_id"],
            "restored_replica_id": restored["project"]["replica_id"],
            "source_revision": source["project"]["revision"], "restored_revision": restored["project"]["revision"],
            "selected_take_id": source["takes"][0]["id"], "original_audio_sha256": audio["sha256"],
            "original_text_sha256": hashlib.sha256(TEXT.encode()).hexdigest(),
            "source_inventory": before["project"], "backup_inventory": backup_files, "restore_inventory": before["restored"],
            "source_inventory_sha256": canonical_hash(before["project"]),
            "backup_inventory_sha256": canonical_hash(backup_files),
            "restore_inventory_sha256": canonical_hash(before["restored"]),
            "backup_manifest_sha256": digest(backup_root / "speech-backup.json"),
            "review_history_transform": "NOT_EXERCISED", "review_records": 0,
            "human_listening": "NOT_RUN", "rights_approval": "NOT_RUN", "installer_lifecycle": "NOT_RUN"}


def write_tone(path: Path) -> dict:
    require(path.is_absolute() and not path.exists(), "RETENTION_NEW_TONE_PATH_REQUIRED")
    no_links(path.parent)
    # Deterministic square wave, never microphone input or generated speech.
    with path.open("xb") as stream:
        with wave.open(stream, "wb") as wav:
            wav.setnchannels(1)
            wav.setsampwidth(2)
            wav.setframerate(48000)
            wav.writeframes(b"".join(struct.pack("<h", 1200 if (i // 120) % 2 else -1200) for i in range(24000)))
    return {"status": "PASS", "sha256": digest(path), "original_text": TEXT}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    tone = modes.add_parser("tone")
    tone.add_argument("--out", type=Path, required=True)
    check = modes.add_parser("verify")
    check.add_argument("--root", type=Path, required=True)
    args = parser.parse_args()
    try:
        result = write_tone(args.out) if args.mode == "tone" else verify(args.root)
    except (OSError, ValueError, KeyError, TypeError, sqlite3.Error) as error:
        print(json.dumps({"status": "FAIL", "reason": str(error)}))
        raise SystemExit(1)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
