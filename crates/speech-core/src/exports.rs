use crate::{audio,error::{error,require,Result},model::*,service,storage::{Project,read_state,save},util};
use std::{collections::HashSet,fs,path::{Path,PathBuf},time::Duration};
use rusqlite::{Connection,OpenFlags};
use std::io::Read;

pub fn export_blockers(s:&ProjectState,mode:&str)->Vec<String> {
    let mut errors=Vec::new();
    if s.lines.is_empty() { errors.push("No script lines exist.".into()); }
    for line in &s.lines {
        match line.selected_take_id.as_ref().and_then(|id|s.takes.iter().find(|t|&t.id==id)) {
            None=>errors.push(format!("Line {} has no selected take.",line.position+1)),
            Some(t)=>{
                if !service::current_take(s,t) {errors.push(format!("Line {} has a historical take.",line.position+1));}
                if mode=="delivery" {
                    for scope in ["listening","rights"] {if !service::approved(s,t,scope) {errors.push(format!("Line {} needs {} review.",line.position+1,scope));}}
                }
            }
        }
    }errors
}
fn stage_destination(root:&Path,destination:&Path)->Result<(PathBuf,PathBuf)> {
    let target=util::create_destination(destination)?;
    require(!target.starts_with(root),"PATH_REJECTED","Choose a destination outside the active project.")?;
    let parent=target.parent().ok_or_else(||error("PATH_REJECTED","Missing destination parent."))?;
    let stage=parent.join(format!(".speech-staging-{}",util::id()));fs::create_dir(&stage)?;Ok((target,stage))
}
fn copy_new(source:&Path,destination:&Path)->Result<()> {
    util::no_links(source)?;util::no_links(destination)?;
    let mut input=fs::File::open(source)?;let mut output=fs::OpenOptions::new().write(true).create_new(true).open(destination)?;
    let copied=std::io::copy(&mut (&mut input).take(512*1024*1024+1),&mut output)?;require(copied<=512*1024*1024,"LIMIT_EXCEEDED","Source grew beyond the copy limit.")?;output.sync_all()?;Ok(())
}
fn finalize_directory(stage:&Path,target:&Path)->Result<()> {
    // Reserve the destination before moving files. Never rename over an existing directory.
    fs::create_dir(target)?;
    let mut entries:Vec<_>=fs::read_dir(stage)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e|e.file_name()=="VERIFIED.txt");
    for entry in entries {fs::rename(entry.path(),target.join(entry.file_name()))?;}
    fs::remove_dir(stage)?;Ok(())
}
impl Project {
    pub fn export(&mut self,expected:u32,destination:&Path,mode:&str,profile:&str,include_text:bool)->Result<serde_json::Value> {
        require(expected==self.state.project.revision,"REVISION_CONFLICT","Review a fresh export after edits.")?;
        require(mode=="delivery"||mode=="review","INVALID_INPUT","Choose delivery or clearly labeled review output.")?;
        require(profile=="pcm16-48k/v1"||profile=="original/v1","UNSUPPORTED","Unsupported delivery profile.")?;
        let blockers=export_blockers(&self.state,mode);require(blockers.is_empty(),"EXPORT_BLOCKED",&blockers.join(" "))?;
        self.verify_media()?;
        let (target,stage)=stage_destination(&self.root,destination)?;fs::create_dir(stage.join("audio"))?;
        let mut items=Vec::new();
        for line in &self.state.lines {
            let take=self.state.takes.iter().find(|t|Some(&t.id)==line.selected_take_id.as_ref()).ok_or_else(||error("EXPORT_BLOCKED","Missing selected take."))?;
            let speaker=self.state.speakers.iter().find(|s|s.id==line.speaker_id).ok_or_else(||error("INVALID_INPUT","Speaker missing."))?;
            let source=util::contained(&self.root,&take.audio.relative_path)?;
            let filename=format!("audio/{:04}-{}.wav",line.position+1,take.id);
            let destination=util::contained(&stage,&filename)?;
            let mut audio=if profile=="pcm16-48k/v1" {audio::convert_pcm16_48k(&source,&destination)?} else {copy_new(&source,&destination)?;audio::inspect(&destination)?};
            audio.relative_path=filename.clone();
            let revision=service::current_revision(&self.state,&line.id)?;
            items.push(ExportItem{take_id:take.id.clone(),line_id:line.id.clone(),line_revision_id:take.line_revision_id.clone(),speaker:speaker.name.clone(),filename,origin:take.origin.clone(),source_sha256:take.audio.sha256.clone(),input_fingerprint:take.input_fingerprint.clone(),source_text_sha256:util::hash(revision.text.as_bytes()),effective_text_sha256:util::hash(revision.prepared_text.as_bytes()),voice_profile:take.profile.clone(),voice_binding:if take.origin=="generated" {"sapi_exact_token_at_execution"} else {"recording_association_not_voice_authentication"}.into(),source_reference:revision.source.clone(),audio,text:if include_text {Some(revision.text.clone())} else {None},listening_reviewed:service::approved(&self.state,take,"listening"),rights_declared:service::approved(&self.state,take,"rights"),processing:if profile=="original/v1" {"original bytes; no conversion"} else {"rubato FftFixedInOut 0.16.2 when rate differs; filter delay discarded, tail padded to nearest source-duration frame; PCM16 nearest rounding; no dither, gain, downmix or normalization"}.into()});
        }
        let manifest=ExportManifest{schema_version:"speech-export/0.1".into(),id:util::id(),project_id:self.state.project.id.clone(),project_revision:expected,created_at:util::now(),mode:mode.into(),profile:profile.into(),disclosure:if mode=="review" {"INTERNAL REVIEW — not approved for production delivery. Generated takes are synthetic speech."} else {"Generated takes are synthetic speech. Listening and rights declarations are owner attestations, not signatures or legal certification."}.into(),items};
        util::write_json_new(&stage.join("speech-export.json"),&manifest)?;
        verify_export(&stage)?;
        // Marker is created only after independent byte verification; verify never trusts it alone.
        util::write_new(&stage.join("VERIFIED.txt"),b"Inspect speech-export.json and verify actual audio. This marker is not a signature.\n")?;
        finalize_directory(&stage,&target)?;
        let digest=util::hash_file(&target.join("speech-export.json"),util::MAX_JSON)?.0;
        let record=ExportRecord{id:manifest.id.clone(),created_at:manifest.created_at.clone(),mode:mode.into(),profile:profile.into(),file_count:manifest.items.len() as u32,manifest_sha256:digest};
        let recorded=self.mutate(expected,"export_record",|s|{s.exports.push(record);Ok(())}).is_ok();
        Ok(serde_json::json!({"status":if recorded {"exported"} else {"exported_record_not_saved"},"manifest":manifest,"recorded_in_project":recorded,"warning":if recorded {""} else {"Files were exported and verified, but saving the project export record failed. Do not repeat blindly; verify this destination."}}))
    }
    pub fn backup(&self,destination:&Path)->Result<BackupManifest> {
        self.verify_media()?;let (target,stage)=stage_destination(&self.root,destination)?;
        let dbpath=stage.join("speech.sqlite");
        {let mut connection=Connection::open(&dbpath)?;
            {let backup=rusqlite::backup::Backup::new(&self.conn,&mut connection)?;backup.run_to_completion(64,Duration::from_millis(5),None)?;}
            connection.execute_batch("PRAGMA journal_mode=DELETE;")?;
        }
        let snapshot=Connection::open_with_flags(&dbpath,OpenFlags::SQLITE_OPEN_READ_ONLY)?;let state=read_state(&snapshot)?;drop(snapshot);
        copy_new(&self.root.join("project.json"),&stage.join("project.json"))?;
        let mut names=HashSet::new();names.insert("speech.sqlite".to_string());names.insert("project.json".to_string());
        for take in &state.takes {if names.insert(take.audio.relative_path.clone()) {
            let dest=util::contained(&stage,&take.audio.relative_path)?;fs::create_dir_all(dest.parent().ok_or_else(||error("PATH_REJECTED","No media parent."))?)?;
            copy_new(&util::contained(&self.root,&take.audio.relative_path)?,&dest)?;
        }}
        let mut files=Vec::new();let mut names:Vec<_>=names.into_iter().collect();names.sort();
        for path in names {let (sha256,bytes)=util::hash_file(&util::contained(&stage,&path)?,512*1024*1024)?;files.push(BackupFile{path,bytes,sha256});}
        let manifest=BackupManifest{schema_version:"speech-backup/0.1".into(),project_id:state.project.id,revision:state.project.revision,created_at:util::now(),files};
        util::write_json_new(&stage.join("speech-backup.json"),&manifest)?;verify_backup(&stage)?;finalize_directory(&stage,&target)?;Ok(manifest)
    }
}
fn verify_export_inventory(root:&Path, expected:&HashSet<String>)->Result<()> {
    // Exports must not masquerade as verified bundles while carrying unlisted files,
    // nested directories or links. A marker is optional during staging, and ignored
    // as evidence of correctness: the actual WAVs and manifest are checked below.
    let mut found=HashSet::new();
    let mut top=HashSet::new();
    let mut entries=0usize;
    for entry in fs::read_dir(root)? {
        entries+=1;
        require(entries<=expected.len()+3,"LIMIT_EXCEEDED","Export has too many filesystem entries.")?;
        let entry=entry?;let path=entry.path();util::no_links(&path)?;
        let name=entry.file_name();
        let name=name.to_str().ok_or_else(||error("PATH_REJECTED","Export filename is not portable UTF-8."))?;
        require(top.insert(name.to_ascii_lowercase()),"INVALID_INPUT","Case-colliding export members are unsupported.")?;
        if name=="audio" {
            require(entry.file_type()?.is_dir(),"INVALID_INPUT","Export audio folder is invalid.")?;
            for child in fs::read_dir(&path)? {
                entries+=1;
                require(entries<=expected.len()+3,"LIMIT_EXCEEDED","Export has too many filesystem entries.")?;
                let child=child?;let child_path=child.path();util::no_links(&child_path)?;
                let filename=child.file_name();
                let filename=filename.to_str().ok_or_else(||error("PATH_REJECTED","Export audio filename is not portable UTF-8."))?;
                let relative=format!("audio/{filename}");
                require(child.file_type()?.is_file()&&expected.contains(&relative)&&found.insert(relative),"INVALID_INPUT","Unlisted or duplicate export audio member.")?;
            }
        } else {
            require(entry.file_type()?.is_file()&&(name=="speech-export.json"||name=="VERIFIED.txt"),"INVALID_INPUT","Unexpected export member.")?;
        }
    }
    require(found==*expected&&top.contains("speech-export.json")&&top.contains("audio"),"INVALID_INPUT","Export audio inventory is incomplete or inconsistent.")
}
pub fn verify_export(path:&Path)->Result<ExportManifest> {
    let root=util::absolute_directory(path)?;let m:ExportManifest=util::read_json(&root.join("speech-export.json"))?;
    require(m.schema_version=="speech-export/0.1"&&util::valid_id(&m.id)&&util::valid_id(&m.project_id)&&!m.items.is_empty()&&m.items.len()<=1000,"INVALID_INPUT","Invalid speech export manifest.")?;
    require(["review","delivery"].contains(&m.mode.as_str())&&["original/v1","pcm16-48k/v1"].contains(&m.profile.as_str()),"UNSUPPORTED","Unsupported export mode/profile.")?;
    let mut names=HashSet::new();let mut ids=HashSet::new();let mut take_ids=HashSet::new();
    let mut expected_audio=HashSet::new();
    for item in &m.items {
        util::safe_relative(&item.filename)?;
        require(item.filename.starts_with("audio/")&&item.filename.ends_with(".wav")&&item.filename[6..].find('/').is_none(),"INVALID_INPUT","Exported audio must be in the audio directory.")?;
        require(names.insert(item.filename.to_ascii_lowercase())&&expected_audio.insert(item.filename.clone())&&ids.insert(&item.line_id)&&take_ids.insert(&item.take_id)&&util::valid_id(&item.take_id)&&util::valid_id(&item.line_id)&&util::valid_id(&item.line_revision_id)&&util::valid_hash(&item.source_sha256)&&item.audio.relative_path==item.filename,"INVALID_INPUT","Duplicate or invalid export identity/path.")?;
        require(util::valid_hash(&item.input_fingerprint)&&util::valid_hash(&item.source_text_sha256)&&util::valid_hash(&item.effective_text_sha256),"INVALID_INPUT","Invalid speech-source fingerprint.")?;
        require((item.origin=="generated"&&item.voice_binding=="sapi_exact_token_at_execution"&&item.voice_profile.is_some())||(item.origin=="recording"&&item.voice_binding=="recording_association_not_voice_authentication"),"INVALID_INPUT","Invalid voice provenance disposition.")?;
        if let Some(profile)=&item.voice_profile {crate::validate::profile(profile)?;}
        if let Some(text)=&item.text {require(util::hash(text.as_bytes())==item.source_text_sha256,"INVALID_INPUT","Exported spoken text does not match its digest.")?;}
        if m.mode=="delivery" {require(item.listening_reviewed&&item.rights_declared,"EXPORT_BLOCKED","Delivery is missing review declarations.")?;}
        let mut measured=audio::inspect(&util::contained(&root,&item.filename)?)?;measured.relative_path=item.filename.clone();
        require(measured==item.audio,"MEDIA_CORRUPT","Exported audio does not match its actual measured metadata.")?;
        if m.profile=="pcm16-48k/v1" {require(measured.sample_rate==48000&&measured.bits_per_sample==16,"INVALID_WAV","Export does not match the selected consumer profile.")?;}
    }
    verify_export_inventory(&root,&expected_audio)?;
    Ok(m)
}
fn backup_member(path:&str)->bool {
    if path=="speech.sqlite"||path=="project.json" {return true;}
    let parts:Vec<_>=path.split('/').collect();
    if parts.len()!=4||parts[0]!="media"||parts[1]!="sha256" {return false;}
    let Some(hash)=parts[3].strip_suffix(".wav") else {return false;};
    util::valid_hash(hash)&&parts[2]==&hash[..2]
}
fn backup_inventory(root:&Path,files:&HashSet<String>)->Result<()> {
    // Inspect before SQLite opens anything: WAL/SHM/journals and undeclared files
    // are not portable backup state and must never influence a restore.
    let mut found=HashSet::new();let mut pending=vec![root.to_path_buf()];let mut entries=0usize;
    while let Some(dir)=pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry=entry?;entries+=1;
            require(entries<=11000,"LIMIT_EXCEEDED","Backup has too many filesystem entries.")?;
            let path=entry.path();util::no_links(&path)?;
            let relative=path.strip_prefix(root).map_err(|_|error("PATH_REJECTED","Backup path escaped its root."))?;
            let relative=relative.to_str().ok_or_else(||error("PATH_REJECTED","Backup filename is not portable UTF-8."))?.replace('\\',"/");
            util::safe_relative(&relative)?;
            if entry.file_type()?.is_dir() {
                let prefix=format!("{relative}/");
                require(files.iter().any(|name|name.starts_with(&prefix)),"INVALID_INPUT","Unexpected backup directory.")?;
                pending.push(path);
            } else {
                require(entry.file_type()?.is_file()&&(relative=="speech-backup.json"||files.contains(&relative)),"INVALID_INPUT","Undeclared backup file or SQLite sidecar.")?;
                found.insert(relative);
            }
        }
    }
    require(found.len()==files.len()+1&&files.iter().all(|name|found.contains(name))&&found.contains("speech-backup.json"),"INVALID_INPUT","Backup filesystem inventory is incomplete.")
}
pub fn verify_backup(path:&Path)->Result<BackupManifest> {
    let root=util::absolute_directory(path)?;let m:BackupManifest=util::read_json(&root.join("speech-backup.json"))?;
    require(m.schema_version=="speech-backup/0.1"&&m.files.len()<=10002&&util::valid_id(&m.project_id),"INVALID_INPUT","Invalid backup manifest.")?;
    let mut names=HashSet::new();let mut folded=HashSet::new();let mut total=0u64;
    for f in &m.files {
        util::safe_relative(&f.path)?;
        require(backup_member(&f.path)&&names.insert(f.path.clone())&&folded.insert(f.path.to_ascii_lowercase())&&util::valid_hash(&f.sha256),"INVALID_INPUT","Unexpected or duplicate backup member.")?;
        total=total.saturating_add(f.bytes);require(total<=8*1024*1024*1024,"LIMIT_EXCEEDED","Backup exceeds supported bounds.")?;
    }
    require(names.contains("speech.sqlite")&&names.contains("project.json"),"INVALID_INPUT","Incomplete backup.")?;
    backup_inventory(&root,&names)?;
    for f in &m.files {let actual=util::hash_file(&util::contained(&root,&f.path)?,512*1024*1024)?;require(actual==(f.sha256.clone(),f.bytes),"MEDIA_CORRUPT","Backup member hash/size mismatch.")?;}
    let mut header=[0u8;20];fs::File::open(root.join("speech.sqlite"))?.read_exact(&mut header)?;
    require(&header[..16]==b"SQLite format 3\0"&&header[18]==1&&header[19]==1,"INVALID_INPUT","Backup database must be a checkpointed rollback-journal snapshot, not live WAL state.")?;
    let state=Project::inspect(&root)?;
    require(state.project.id==m.project_id&&state.project.revision==m.revision,"INVALID_INPUT","Backup and project disagree.")?;
    let mut required=HashSet::from(["speech.sqlite".to_string(),"project.json".to_string()]);
    required.extend(state.takes.iter().map(|t|t.audio.relative_path.clone()));
    require(names==required,"INVALID_INPUT","Backup must contain exactly the referenced original audio and project records.")?;
    Project::verify_readonly(&root)?;
    Ok(m)
}
pub fn restore(source:&Path,destination:&Path)->Result<Project> {
    let source=util::absolute_directory(source)?;let m=verify_backup(&source)?;
    let (target,stage)=stage_destination(&source,destination)?;
    for file in &m.files {let out=util::contained(&stage,&file.path)?;fs::create_dir_all(out.parent().ok_or_else(||error("PATH_REJECTED","Invalid backup path."))?)?;copy_new(&util::contained(&source,&file.path)?,&out)?;require(util::hash_file(&out,512*1024*1024)?==(file.sha256.clone(),file.bytes),"INPUT_CHANGED","Backup changed during restore.")?;}
    let mut conn=Connection::open(stage.join("speech.sqlite"))?;let mut state=read_state(&conn)?;let expected=state.project.revision;
    state.project.replica_id=util::id();state.project.revision=expected.checked_add(1).ok_or_else(||error("LIMIT_EXCEEDED","Revision exhausted."))?;
    state.project.updated_at=util::now();
    for r in &mut state.reviews {r.basis="imported_history".into();}
    for j in &mut state.jobs {if ["running","validating","planned"].contains(&j.status.as_str()) {j.status="interrupted".into();j.error_code=Some("RESTORED_WITHOUT_EXECUTION_AUTHORITY".into());}}
    save(&mut conn,&state,Some(expected),"restore_replica")?;conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode=DELETE;")?;drop(conn);
    // This marker is an allocated staging copy, never the source backup.
    fs::remove_file(stage.join("project.json"))?;
    util::write_json_new(&stage.join("project.json"),&serde_json::json!({"schema_version":"speech-workspace/0.1","project_id":state.project.id,"replica_id":state.project.replica_id,"storage_version":1}))?;
    for dir in ["media/sha256","derived/sha256","cache/waveforms","staging"] {fs::create_dir_all(stage.join(dir))?;}
    Project::inspect(&stage)?;finalize_directory(&stage,&target)?;Project::open(&target)
}
