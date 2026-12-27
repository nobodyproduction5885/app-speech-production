//! Review regressions. These require actual Cargo execution; source checks are not
//! a substitute. Fixtures below are deterministic tones, never voice performances.
use speech_core::{audio,exports,model::*,service::Mutation,storage::Project,util,validate};
use std::{fs,path::Path};

fn project(root:&Path)->Project {
    let mut p=Project::create(&root.join("project"),"Review fixture","en-US").unwrap();
    p.apply(Mutation::AddLines{expected_revision:0,script:ScriptInput{schema_version:"speech-script/0.1".into(),lines:vec![ScriptLineInput{speaker:"Narrator".into(),text:"A test line.".into(),scene:"Review".into(),language:"en-US".into(),source:None}]}}).unwrap();p
}
fn recording(p:&mut Project,root:&Path)->Take {
    let path=root.join("fixture.wav");
    if !path.exists(){let mut writer=hound::WavWriter::create(&path,hound::WavSpec{channels:1,sample_rate:48000,bits_per_sample:16,sample_format:hound::SampleFormat::Int}).unwrap();for i in 0..4800 {writer.write_sample(if i%2==0{1000i16}else{-1000i16}).unwrap();}writer.finalize().unwrap();}
    let line=p.state.lines[0].id.clone();p.import_take(p.state.project.revision,&line,&path,"Synthetic source, not speech.").unwrap()
}
fn bind_and_begin(p:&mut Project)->Job {
    p.apply(Mutation::AddProfile{expected_revision:p.state.project.revision,name:"Fixture".into(),voice_key:"a".repeat(64),voice_label:"Synthetic identity".into(),language:"en-US".into(),rate:0,volume:80}).unwrap();
    let r=p.state.line_revisions.last().unwrap().clone();let profile=p.state.profiles.last().unwrap().id.clone();
    p.apply(Mutation::ReviseLine{expected_revision:p.state.project.revision,line_id:r.line_id,text:r.text,prepared_text:r.prepared_text,language:r.language,profile_id:Some(profile)}).unwrap();
    let plan=p.plan_job(&p.state.lines[0].id,&util::id(),30).unwrap();p.begin_job(&plan).unwrap().0
}
fn rewrite_manifest(root:&Path,m:&BackupManifest){fs::write(root.join("speech-backup.json"),serde_json::to_vec_pretty(m).unwrap()).unwrap();}

#[test] fn mismatched_take_fingerprint_is_rejected(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());recording(&mut p,d.path());p.state.takes[0].input_fingerprint="b".repeat(64);assert_eq!(validate::state(&p.state).unwrap_err().code,"INVALID_INPUT");}
#[test] fn recording_cannot_claim_a_generated_job(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());recording(&mut p,d.path());p.state.takes[0].job_id=Some(util::id());assert_eq!(validate::state(&p.state).unwrap_err().code,"INVALID_INPUT");}
#[test] fn generated_take_requires_a_real_linked_job(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());recording(&mut p,d.path());p.state.takes[0].origin="generated".into();assert_eq!(validate::state(&p.state).unwrap_err().code,"INVALID_INPUT");}
#[test] fn job_input_cannot_disagree_with_revision(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());bind_and_begin(&mut p);p.state.jobs[0].effective_text="Other words".into();assert_eq!(validate::state(&p.state).unwrap_err().code,"INVALID_INPUT");}
#[test] fn successful_job_requires_a_take(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());bind_and_begin(&mut p);p.state.jobs[0].status="succeeded".into();assert_eq!(validate::state(&p.state).unwrap_err().code,"INVALID_INPUT");}
#[test] fn wrong_voice_snapshot_is_rejected(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());bind_and_begin(&mut p);recording(&mut p,d.path());p.state.takes[0].profile.as_mut().unwrap().volume=60;assert_eq!(validate::state(&p.state).unwrap_err().code,"INVALID_INPUT");}
#[test] fn full_audio_metadata_is_verified(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());recording(&mut p,d.path());p.state.takes[0].audio.sample_rate=24000;p.state.takes[0].audio.duration_seconds=0.2;assert!(validate::state(&p.state).is_ok());assert_eq!(p.verify_media().unwrap_err().code,"MEDIA_CORRUPT");}
#[test] fn duplicate_audio_references_are_each_checked(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());recording(&mut p,d.path());recording(&mut p,d.path());p.state.takes[1].audio.bits_per_sample=24;assert_eq!(p.state.takes[0].audio.sha256,p.state.takes[1].audio.sha256);assert_eq!(p.verify_media().unwrap_err().code,"MEDIA_CORRUPT");}
#[test] fn readonly_verification_works_under_writer_lock(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());recording(&mut p,d.path());let before=p.state.clone();Project::verify_readonly(&p.root).unwrap();assert_eq!(Project::inspect(&p.root).unwrap(),before);}
#[test] fn readonly_verification_does_not_recover_jobs(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());bind_and_begin(&mut p);let root=p.root.clone();let before=p.state.clone();drop(p);Project::verify_readonly(&root).unwrap();assert_eq!(Project::inspect(&root).unwrap(),before);assert_eq!(before.jobs[0].status,"running");}
#[test] fn declared_sidecars_and_arbitrary_backup_members_are_rejected(){
    for name in ["speech.sqlite-wal","speech.sqlite-shm","speech.sqlite-journal",".session.lock","native-runtime.json"]{
        let d=tempfile::tempdir().unwrap();let p=project(d.path());let backup=d.path().join("backup");let mut m=p.backup(&backup).unwrap();
        fs::write(backup.join(name),b"not backup data").unwrap();let (sha256,bytes)=util::hash_file(&backup.join(name),100).unwrap();m.files.push(BackupFile{path:name.into(),sha256,bytes});rewrite_manifest(&backup,&m);
        assert!(exports::verify_backup(&backup).is_err(),"{name}");assert!(exports::restore(&backup,&d.path().join("restored")).is_err());assert!(!d.path().join("restored").exists());
    }
}
#[test] fn undeclared_backup_file_is_rejected_before_database_open(){let d=tempfile::tempdir().unwrap();let p=project(d.path());let backup=d.path().join("backup");p.backup(&backup).unwrap();fs::write(backup.join("speech.sqlite-wal"),b"untrusted sidecar").unwrap();assert!(exports::verify_backup(&backup).is_err());assert_eq!(fs::read(backup.join("speech.sqlite-wal")).unwrap(),b"untrusted sidecar");}
#[test] fn live_wal_database_header_is_rejected_without_sidecar_creation(){let d=tempfile::tempdir().unwrap();let p=project(d.path());let backup=d.path().join("backup");let mut m=p.backup(&backup).unwrap();let mut bytes=fs::read(backup.join("speech.sqlite")).unwrap();bytes[18]=2;bytes[19]=2;fs::write(backup.join("speech.sqlite"),&bytes).unwrap();let file=m.files.iter_mut().find(|f|f.path=="speech.sqlite").unwrap();file.sha256=util::hash(&bytes);rewrite_manifest(&backup,&m);assert!(exports::verify_backup(&backup).is_err());assert!(!backup.join("speech.sqlite-wal").exists());assert!(!backup.join("speech.sqlite-shm").exists());}
#[test] fn canonical_but_unreferenced_media_is_rejected(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());let take=recording(&mut p,d.path());let source=p.root.join(&take.audio.relative_path);let backup=d.path().join("backup");let mut m=p.backup(&backup).unwrap();let relative=format!("media/sha256/ab/{}.wav","ab".repeat(32));fs::create_dir_all(backup.join("media/sha256/ab")).unwrap();fs::copy(source,backup.join(&relative)).unwrap();let (sha256,bytes)=util::hash_file(&backup.join(&relative),audio::MAX_AUDIO_BYTES).unwrap();m.files.push(BackupFile{path:relative,sha256,bytes});rewrite_manifest(&backup,&m);assert!(exports::verify_backup(&backup).is_err());}
#[test] fn backup_and_restore_keep_originals(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());let take=recording(&mut p,d.path());let backup=d.path().join("backup");p.backup(&backup).unwrap();let restored=exports::restore(&backup,&d.path().join("restored")).unwrap();restored.verify_media().unwrap();assert_eq!(restored.state.takes[0].audio,take.audio);assert_ne!(restored.state.project.replica_id,p.state.project.replica_id);}

#[test] fn planning_from_snapshot_does_not_require_a_writer(){let d=tempfile::tempdir().unwrap();let mut p=project(d.path());bind_and_begin(&mut p);let before=p.state.clone();let snapshot=Project::inspect(&p.root).unwrap();speech_core::service::plan_job(&snapshot,&snapshot.lines[0].id,&util::id(),30).unwrap();assert_eq!(Project::inspect(&p.root).unwrap(),before);}


#[test]
fn review_cannot_trust_changed_audio_metadata_with_unchanged_hash() {
    use speech_core::Session;
    let d=tempfile::tempdir().unwrap();
    let mut p=project(d.path());
    let take=recording(&mut p,d.path());
    let expected=p.state.project.revision;
    p.state.takes[0].audio.sample_rate=24000;
    p.state.takes[0].audio.duration_seconds=0.2;
    // A structurally valid but dishonest database record can still be loaded.
    p.mutate(expected,"synthetic_metadata_corruption",|_|Ok(())).unwrap();
    let direct=p.apply(Mutation::SelectTake{expected_revision:p.state.project.revision,take_id:take.id.clone()}).unwrap_err();
    assert_eq!(direct.code,"MEDIA_CORRUPT");
    let root=p.root.clone();drop(p);
    let session=Session::new();let opened=session.open(&root).unwrap();
    let err=session.apply(Mutation::SelectTake{expected_revision:opened.project.revision,take_id:take.id}).unwrap_err();
    assert_eq!(err.code,"MEDIA_CORRUPT");
}

#[test]
fn export_verify_rejects_undeclared_siblings_and_nested_audio() {
    let d=tempfile::tempdir().unwrap();let mut p=project(d.path());
    let t=recording(&mut p,d.path());
    p.apply(Mutation::SelectTake{expected_revision:p.state.project.revision,take_id:t.id}).unwrap();
    let out=d.path().join("review-export");
    p.export(p.state.project.revision,&out,"review","original/v1",false).unwrap();
    exports::verify_export(&out).unwrap();
    fs::write(out.join("unlisted.txt"),b"unexpected").unwrap();
    assert_eq!(exports::verify_export(&out).unwrap_err().code,"INVALID_INPUT");
    fs::remove_file(out.join("unlisted.txt")).unwrap();
    fs::create_dir(out.join("audio").join("nested")).unwrap();
    assert_eq!(exports::verify_export(&out).unwrap_err().code,"INVALID_INPUT");
    fs::remove_dir(out.join("audio").join("nested")).unwrap();
    fs::write(out.join("audio").join("other.wav"),b"unlisted sound").unwrap();
    assert_eq!(exports::verify_export(&out).unwrap_err().code,"INVALID_INPUT");
}

#[test]
fn export_verify_rejects_reused_take_identity() {
    let d=tempfile::tempdir().unwrap();let mut p=project(d.path());
    let t1=recording(&mut p,d.path());
    p.apply(Mutation::SelectTake{expected_revision:p.state.project.revision,take_id:t1.id.clone()}).unwrap();
    let line=p.state.lines[0].id.clone();
    p.apply(Mutation::AddLines{expected_revision:p.state.project.revision,script:ScriptInput{schema_version:"speech-script/0.1".into(),lines:vec![ScriptLineInput{speaker:"Narrator".into(),text:"Another test line.".into(),scene:"Review".into(),language:"en-US".into(),source:None}]}}).unwrap();
    let t2=p.import_take(p.state.project.revision,&p.state.lines[1].id.clone(),&d.path().join("fixture.wav"),"Synthetic source, not speech.").unwrap();
    p.apply(Mutation::SelectTake{expected_revision:p.state.project.revision,take_id:t2.id}).unwrap();
    let out=d.path().join("review-export");
    p.export(p.state.project.revision,&out,"review","original/v1",false).unwrap();
    let mut manifest=exports::verify_export(&out).unwrap();
    assert_eq!(manifest.items[0].line_id,line);
    manifest.items[1].take_id=manifest.items[0].take_id.clone();
    fs::write(out.join("speech-export.json"),serde_json::to_vec(&manifest).unwrap()).unwrap();
    assert_eq!(exports::verify_export(&out).unwrap_err().code,"INVALID_INPUT");
}
