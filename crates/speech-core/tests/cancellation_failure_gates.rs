//! Deterministic failure/cancellation state-machine acceptance.
//! No SAPI process is launched, no fallback voice, no external project touched.
//! Actual live-worker cancellation remains a separate Windows acceptance gate.
use speech_core::{
    model::{BatchInput, ScriptInput, ScriptLineInput},
    service::Mutation,
    storage::Project,
    util, Session,
};
use std::{fs, path::Path, sync::atomic::AtomicBool};

fn bound_project(path: &Path, lines: usize) -> Project {
    let mut p = Project::create(path, "Failure fixture", "en-US").unwrap();
    let script = ScriptInput {
        schema_version: "speech-script/0.1".into(),
        lines: (0..lines)
            .map(|i| ScriptLineInput {
                speaker: "Narrator".into(),
                text: format!("Deterministic synthetic line {i}."),
                scene: "Failure contract".into(),
                language: "en-US".into(),
                source: None,
            })
            .collect(),
    };
    p.apply(Mutation::AddLines {
        expected_revision: p.state.project.revision,
        script,
    })
    .unwrap();
    p.apply(Mutation::AddProfile {
        expected_revision: p.state.project.revision,
        name: "Explicit fixture voice".into(),
        voice_key: "a".repeat(64),
        voice_label: "Synthetic no-device identity".into(),
        language: "en-US".into(),
        rate: 0,
        volume: 80,
    })
    .unwrap();
    let profile_id = p.state.profiles[0].id.clone();
    for line in p.state.lines.clone() {
        let revision = p
            .state
            .line_revisions
            .iter()
            .find(|r| r.id == line.current_revision_id)
            .unwrap()
            .clone();
        p.apply(Mutation::ReviseLine {
            expected_revision: p.state.project.revision,
            line_id: line.id,
            text: revision.text,
            prepared_text: revision.prepared_text,
            language: revision.language,
            profile_id: Some(profile_id.clone()),
        })
        .unwrap();
    }
    p
}

fn synthetic_recording(path: &Path) {
    let mut wav = hound::WavWriter::create(
        path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for sample in 0..4800 {
        wav.write_sample(if sample % 2 == 0 { 2048_i16 } else { -2048_i16 })
            .unwrap();
    }
    wav.finalize().unwrap();
}

#[test]
fn cancelled_finish_retains_no_take_and_request_does_not_replay() {
    let temp = tempfile::tempdir().unwrap();
    let project = temp.path().join("p");
    let mut p = bound_project(&project, 1);
    let line = p.state.lines[0].id.clone();
    let request = util::id();
    let plan = p.plan_job(&line, &request, 30).unwrap();
    let (job, run_now) = p.begin_job(&plan).unwrap();
    assert!(run_now);

    let generated = temp.path().join("unadopted.wav");
    synthetic_recording(&generated);
    let result = p.finish_job(&job.id, &generated, &AtomicBool::new(true));
    assert_eq!(result.unwrap_err().code, "CANCELLED");
    p.fail_job(&job.id, "CANCELLED").unwrap();
    let revision = p.state.project.revision;
    drop(p);

    let mut recovered = Project::open(&project).unwrap();
    assert_eq!(recovered.state.project.revision, revision);
    assert!(recovered.state.takes.is_empty());
    assert_eq!(recovered.state.jobs.len(), 1);
    assert_eq!(recovered.state.jobs[0].status, "cancelled");
    assert_eq!(
        recovered.state.jobs[0].error_code.as_deref(),
        Some("CANCELLED")
    );
    let (previous, execute) = recovered.begin_job(&plan).unwrap();
    assert!(!execute, "same request ID is historical; do not rerender");
    assert_eq!(previous.id, job.id);
    assert!(recovered.state.takes.is_empty());
    assert_eq!(recovered.state.jobs.len(), 1);
}

#[test]
fn missing_worker_records_failure_without_losing_previous_take_or_replay() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("p");
    let mut p = bound_project(&root, 2);
    let recorded_line = p.state.lines[0].id.clone();
    let rendering_line = p.state.lines[1].id.clone();
    let original = temp.path().join("existing-recording.wav");
    synthetic_recording(&original);
    let take = p
        .import_take(
            p.state.project.revision,
            &recorded_line,
            &original,
            "Test-created recording; no real listening/rights review.",
        )
        .unwrap();
    p.apply(Mutation::SelectTake {
        expected_revision: p.state.project.revision,
        take_id: take.id.clone(),
    })
    .unwrap();
    let original_hash = util::hash_file(&original, speech_core::audio::MAX_AUDIO_BYTES).unwrap();
    drop(p);

    let runtime = temp.path().join("no-worker-runtime");
    fs::create_dir(&runtime).unwrap();
    let session = Session::new();
    session.open(&root).unwrap();
    let plan = session.plan(&rendering_line, &util::id(), 30).unwrap();
    let failure = session.run(&plan, &runtime).unwrap_err();
    assert_ne!(failure.code, "CANCELLED");
    let state = session.snapshot().unwrap();
    assert_eq!(state.takes.len(), 1);
    assert_eq!(state.takes[0].id, take.id);
    assert_eq!(
        state.lines[0].selected_take_id.as_deref(),
        Some(take.id.as_str())
    );
    assert_eq!(state.jobs.len(), 1);
    assert_eq!(state.jobs[0].status, "failed");
    assert!(state.jobs[0].take_id.is_none());

    let same_request = session.run(&plan, &runtime).unwrap();
    assert_eq!(same_request.id, state.jobs[0].id);
    assert_eq!(same_request.status, "failed");
    assert_eq!(session.snapshot().unwrap().jobs.len(), 1);
    session.close().unwrap();

    let recovered = Project::inspect(&root).unwrap();
    assert_eq!(recovered.takes.len(), 1);
    assert_eq!(recovered.jobs.len(), 1);
    assert_eq!(
        util::hash_file(&original, speech_core::audio::MAX_AUDIO_BYTES).unwrap(),
        original_hash
    );
}

#[test]
fn batch_failure_does_not_schedule_unattempted_lines() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("p");
    let p = bound_project(&root, 2);
    let lines: Vec<_> = p.state.lines.iter().map(|line| line.id.clone()).collect();
    drop(p);

    let runtime = temp.path().join("no-worker-runtime");
    fs::create_dir(&runtime).unwrap();
    let session = Session::new();
    let state = session.open(&root).unwrap();
    let result = session
        .run_batch(
            &BatchInput {
                schema_version: "speech-batch/0.1".into(),
                expected_revision: state.project.revision,
                line_ids: lines.clone(),
            },
            &runtime,
        )
        .unwrap();

    assert_eq!(result["status"], "partial");
    assert_eq!(result["requested"], 2);
    assert_eq!(result["completed"], 0);
    assert_eq!(
        result["replay"],
        "not automatic; individual job records retained"
    );
    let state = session.snapshot().unwrap();
    assert_eq!(
        state.jobs.len(),
        1,
        "unattempted second line must not be scheduled"
    );
    assert_eq!(state.jobs[0].line_id, lines[0]);
    assert_eq!(state.jobs[0].status, "failed");
    assert!(state.takes.is_empty());
    session.close().unwrap();
    let readback = Project::inspect(&root).unwrap();
    assert_eq!(readback.jobs.len(), 1);
    assert_eq!(readback.lines.len(), 2);
    assert!(readback
        .lines
        .iter()
        .all(|line| line.selected_take_id.is_none()));
}
