//! Offline regressions for exact WAV metadata through the JSON export boundary.
#![cfg(test)]
use speech_core::{
    audio, exports,
    model::{ScriptInput, ScriptLineInput},
    service::Mutation, storage::Project, util,
};
use std::{fs, path::Path, sync::atomic::AtomicBool};

fn synthetic_pcm16(path: &Path) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::create(path, spec).unwrap();
    // Deliberately irregular, non-silent PCM; no SAPI voice/device dependency.
    for i in 0..48_000_i32 {
        let sample = ((i * 7_919 + 104_729) % 43_001 - 21_500) as i16;
        wav.write_sample(sample).unwrap();
    }
    wav.finalize().unwrap();
}

#[test]
fn exact_f64_json_roundtrip_is_required_by_strict_audio_metadata() {
    // Known serde_json default best-effort parsing witness (not a WAV value).
    // Without "float_roundtrip" this loses one ULP, causing a false
    // MEDIA_CORRUPT after the manifest is written and read again.
    let witness = 51.248178375505404_f64;
    let text = serde_json::to_string(&witness).unwrap();
    let parsed: f64 = serde_json::from_str(&text).unwrap();
    assert_eq!(witness.to_bits(), parsed.to_bits(), "JSON must preserve f64 bits");

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("original.wav");
    synthetic_pcm16(&source);
    let measured = audio::inspect(&source).unwrap();
    let json = serde_json::to_vec(&measured).unwrap();
    let readback: speech_core::model::AudioInfo = serde_json::from_slice(&json).unwrap();
    assert_eq!(measured, readback, "PCM metadata must survive the JSON boundary");
}

#[test]
fn generated_take_review_export_is_verified_and_corruption_stays_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("fixture.wav");
    synthetic_pcm16(&original);
    let original_sha = util::hash_file(&original, audio::MAX_AUDIO_BYTES).unwrap();

    let mut project = Project::create(&dir.path().join("project"), "Export regression", "en-US").unwrap();
    project.apply(Mutation::AddLines {
        expected_revision: 0,
        script: ScriptInput {
            schema_version: "speech-script/0.1".into(),
            lines: vec![ScriptLineInput {
                speaker: "Narrator".into(),
                text: "Synthetic export regression text.".into(),
                scene: "Verification".into(),
                language: "en-US".into(),
                source: None,
            }],
        },
    }).unwrap();
    project.apply(Mutation::AddProfile {
        expected_revision: project.state.project.revision,
        name: "Test-only voice identity".into(),
        voice_key: "a".repeat(64),
        voice_label: "Synthetic fixture".into(),
        language: "en-US".into(),
        rate: 0,
        volume: 80,
    }).unwrap();

    let line = project.state.lines[0].id.clone();
    let profile = project.state.profiles[0].id.clone();
    project.apply(Mutation::ReviseLine {
        expected_revision: project.state.project.revision,
        line_id: line.clone(),
        text: "Synthetic export regression text.".into(),
        prepared_text: "Synthetic export regression text.".into(),
        language: "en-US".into(),
        profile_id: Some(profile),
    }).unwrap();

    // Exercise the real core's generated-job metadata path without a device.
    let plan = project.plan_job(&line, &util::id(), 30).unwrap();
    let (job, created) = project.begin_job(&plan).unwrap();
    assert!(created);
    let done = project.finish_job(&job.id, &original, &AtomicBool::new(false)).unwrap();
    assert_eq!(done.status, "succeeded");
    let take_id = done.take_id.unwrap();
    project.apply(Mutation::SelectTake {
        expected_revision: project.state.project.revision,
        take_id,
    }).unwrap();

    let destination = dir.path().join("export");
    let revision = project.state.project.revision;
    let result = project.export(revision, &destination, "review", "pcm16-48k/v1", false).unwrap();
    assert_eq!(result["status"], "exported");
    let manifest = exports::verify_export(&destination).unwrap();
    assert_eq!(manifest.mode, "review");
    assert_eq!(manifest.items.len(), 1);
    assert!(!manifest.items[0].listening_reviewed);
    assert!(!manifest.items[0].rights_declared);
    assert_eq!(manifest.items[0].audio.sample_rate, 48_000);
    assert_eq!(manifest.items[0].audio.bits_per_sample, 16);
    assert_eq!(util::hash_file(&original, audio::MAX_AUDIO_BYTES).unwrap(), original_sha);

    // No approximate comparisons: materially altered metadata still fails.
    let path = destination.join("speech-export.json");
    let mut encoded: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let rms = encoded["items"][0]["audio"]["rms"].as_f64().unwrap();
    encoded["items"][0]["audio"]["rms"] = serde_json::json!(rms + 0.01);
    fs::write(&path, serde_json::to_vec(&encoded).unwrap()).unwrap();
    assert_eq!(exports::verify_export(&destination).unwrap_err().code, "MEDIA_CORRUPT");
}
