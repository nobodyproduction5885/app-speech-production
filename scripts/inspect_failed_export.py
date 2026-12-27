#!/usr/bin/env python3
"""Read-only, bounded inspection of one failed Speech Production native review export.

Never mutates the application, original recording, project, or staged export.
CPython's JSON float parser is not serde_json's original best-effort parser:
numeric agreement here does not prove Rust f64 bit-perfect deserialization.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import struct
import wave

MAX_JSON = 2 * 1024 * 1024
MAX_AUDIO = 256 * 1024 * 1024
RUN_RE = re.compile(r"AutoRun-[0-9a-f]{32}\Z", re.I)
STAGE_RE = re.compile(r"\.speech-staging-[0-9a-f-]{32,36}\Z", re.I)


def regular(path: Path, directory: bool) -> None:
    if path.is_symlink() or path.is_junction():
        raise ValueError("REPARSE_MEMBER_REFUSED")
    if directory and not path.is_dir():
        raise ValueError("DIRECTORY_MISSING")
    if not directory and (not path.is_file() or path.stat().st_size > MAX_AUDIO):
        raise ValueError("FILE_MISSING_OR_OVERSIZE")


def json_file(path: Path) -> object:
    regular(path, False)
    if path.stat().st_size > MAX_JSON:
        raise ValueError("JSON_OVERSIZE")
    with path.open("r", encoding="utf-8") as stream:
        return json.load(stream)


def digest(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            hasher.update(chunk)
    return hasher.hexdigest()


def measured_pcm(path: Path) -> dict[str, object]:
    regular(path, False)
    with wave.open(str(path), "rb") as source:
        width = source.getsampwidth()
        channels = source.getnchannels()
        rate = source.getframerate()
        frames = source.getnframes()
        if width not in (2, 3) or channels not in (1, 2) or not 16000 <= rate <= 96000:
            raise ValueError("WAV_FORMAT_UNSUPPORTED")
        if not 0 < frames <= rate * 300:
            raise ValueError("WAV_DURATION_OUT_OF_SCOPE")
        count = 0
        peak = 0.0
        total = 0.0
        scale = float(1 << (8 * width - 1))
        while data := source.readframes(4096):
            if len(data) % width:
                raise ValueError("WAV_TRUNCATED_SAMPLE")
            if width == 2:
                samples = (part[0] for part in struct.iter_unpack("<h", data))
            else:
                samples = (
                    int.from_bytes(data[i : i + width], "little", signed=True)
                    for i in range(0, len(data), width)
                )
            for sample in samples:
                v = sample / scale
                peak = max(peak, abs(v))
                total += v * v
                count += 1
        if count != frames * channels:
            raise ValueError("WAV_FRAME_COUNT_MISMATCH")
    return {
        "sha256": digest(path),
        "bytes": path.stat().st_size,
        "frames": frames,
        "sample_rate": rate,
        "channels": channels,
        "bits_per_sample": width * 8,
        "sample_format": "pcm_signed",
        "duration_seconds": frames / float(rate),
        "peak": peak,
        "rms": math.sqrt(total / count),
        "silent": peak == 0.0,
    }


def inspect(run_root: Path, source_head: str) -> dict[str, object]:
    if not RUN_RE.fullmatch(run_root.name):
        raise ValueError("RUN_ID_INVALID")
    app_data = Path(os.environ.get("LOCALAPPDATA", ""))
    if not app_data.is_absolute():
        raise ValueError("LOCALAPPDATA_REQUIRED")
    accepted = app_data / "Nobodyworld" / "SpeechAcceptance"
    if run_root.parent.resolve() != accepted.resolve():
        raise ValueError("RUN_SCOPE_REFUSED")
    for path in (accepted, run_root, run_root / "Exports"):
        regular(path, True)
    receipt = json_file(run_root / "native-ui-acceptance.json")
    if not isinstance(receipt, dict) or receipt.get("source_head") != source_head:
        raise ValueError("SOURCE_RECEIPT_IDENTITY_MISMATCH")
    stages = sorted(
        x for x in (run_root / "Exports").iterdir()
        if STAGE_RE.fullmatch(x.name) and x.is_dir()
    )
    if len(stages) != 1:
        raise ValueError("EXPECTED_EXACTLY_ONE_RETAINED_STAGE")
    stage = stages[0]
    regular(stage, True)
    audio_root = stage / "audio"
    regular(audio_root, True)
    manifest = json_file(stage / "speech-export.json")
    if not isinstance(manifest, dict) or manifest.get("schema_version") != "speech-export/0.1":
        raise ValueError("MANIFEST_IDENTITY_MISMATCH")
    items = manifest.get("items")
    if not isinstance(items, list) or not 0 < len(items) <= 8:
        raise ValueError("UNEXPECTED_MANIFEST_ITEM_COUNT")
    results = []
    for item in items:
        if not isinstance(item, dict) or not isinstance(item.get("audio"), dict):
            raise ValueError("EXPORT_ITEM_INVALID")
        rel = item.get("filename")
        if not isinstance(rel, str) or not re.fullmatch(r"audio/[a-zA-Z0-9_-]+\.wav", rel):
            raise ValueError("EXPORT_FILE_PATH_REFUSED")
        path = audio_root / rel.split("/", 1)[1]
        actual = measured_pcm(path)
        expected = item["audio"]
        fields = {key: expected.get(key) == value for key, value in actual.items()}
        floats = {
            key: {
                "same_python_binary64": struct.pack("<d", float(expected[key])) == struct.pack("<d", float(actual[key])),
                "expected_hex": float(expected[key]).hex(),
                "measured_hex": float(actual[key]).hex(),
            }
            for key in ("duration_seconds", "peak", "rms")
            if isinstance(expected.get(key), (int, float))
        }
        results.append({
            "sha256_match": fields["sha256"],
            "byte_count_match": fields["bytes"],
            "pcm_fields_match": all(fields[k] for k in (
                "frames", "sample_rate", "channels", "bits_per_sample", "sample_format"
            )),
            "float_comparisons": floats,
            "field_equality": fields,
        })
    return {
        "schema": "speech-failed-export-forensics/0.1",
        "status": "READ_ONLY_INSPECTION_COMPLETE",
        "source_head": source_head,
        "native_receipt_status": receipt.get("status"),
        "retained_stage_count": len(stages),
        "manifest_items": len(results),
        "measurements": results,
        "rust_float_roundtrip": "NOT_PROVEN_BY_PYTHON_PARSER",
        "files_modified": 0,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-root", required=True, type=Path)
    parser.add_argument("--source-head", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.source_head, re.I):
        parser.error("SOURCE_HEAD_INVALID")
    try:
        print(json.dumps(inspect(args.run_root, args.source_head), indent=2))
    except (ValueError, OSError, KeyError, TypeError, wave.Error) as error:
        # Do not emit arbitrary paths or private content from the exception.
        print(json.dumps({"status": "BLOCKED", "category": type(error).__name__,
                          "files_modified": 0}))
        raise SystemExit(1) from None


if __name__ == "__main__":
    main()
