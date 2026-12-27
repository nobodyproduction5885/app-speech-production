use crate::{audio,error::{error,require,Result},model::*,storage::Project,util,validate};
use std::{fs::{self,File,OpenOptions},io::Read,path::Path};

pub use crate::model::Mutation;
impl Mutation { pub fn expected_revision(&self)->u32 { match self {
    Self::AddLines{expected_revision,..}|Self::ReviseLine{expected_revision,..}|Self::AddProfile{expected_revision,..}|Self::SelectTake{expected_revision,..}|Self::ReviewTake{expected_revision,..}|Self::RenameProject{expected_revision,..}=>*expected_revision
}} }
pub fn current_revision<'a>(s:&'a ProjectState,line_id:&str)->Result<&'a LineRevision> {
    let line=s.lines.iter().find(|l|l.id==line_id).ok_or_else(||error("NOT_FOUND","Line not found."))?;
    s.line_revisions.iter().find(|r|r.id==line.current_revision_id).ok_or_else(||error("DATABASE_ERROR","Current line revision is missing."))
}
pub fn fingerprint(revision:&LineRevision,profile:Option<&VoiceProfile>)->Result<String> {
    util::hash_value(&(revision.id.as_str(),revision.text.as_str(),revision.prepared_text.as_str(),revision.language.as_str(),profile))
}
pub fn current_take(s:&ProjectState,t:&Take)->bool {
    current_revision(s,&t.line_id).map(|r|r.id==t.line_revision_id&&fingerprint(r,t.profile.as_ref()).ok().as_deref()==Some(t.input_fingerprint.as_str())).unwrap_or(false)
}
pub fn approved(s:&ProjectState,t:&Take,scope:&str)->bool {
    s.reviews.iter().rev().find(|r|r.take_id==t.id&&r.scope==scope&&r.audio_sha256==t.audio.sha256).is_some_and(|r|r.decision=="approve"&&r.basis=="owner_attested")
}
pub fn plan_job(state:&ProjectState,line_id:&str,request_id:&str,timeout:u32)->Result<JobPlan> {
    require(util::valid_id(request_id)&&(5..=600).contains(&timeout),"INVALID_INPUT","A UUID request ID and timeout from 5 to 600 seconds are required.")?;
    let revision=current_revision(state,line_id)?;
    let p=revision.profile_id.as_ref().and_then(|id|state.profiles.iter().find(|p|&p.id==id)).ok_or_else(||error("VOICE_UNAVAILABLE","Assign an explicit voice profile first."))?;
    require(revision.language.eq_ignore_ascii_case(&p.language),"UNSUPPORTED_LANGUAGE","The line language must match the selected voice profile.")?;
    Ok(JobPlan{schema_version:"speech-job/0.1".into(),project_id:state.project.id.clone(),replica_id:state.project.replica_id.clone(),expected_revision:state.project.revision,request_id:request_id.into(),line_id:line_id.into(),line_revision_id:revision.id.clone(),input_fingerprint:fingerprint(revision,Some(p))?,profile:p.clone(),effective_text:revision.prepared_text.clone(),timeout_seconds:timeout})
}
impl Project {
    pub fn apply(&mut self,command:Mutation)->Result<ProjectState> {
        let expected=command.expected_revision();
        // This invariant belongs to the product core, not only the desktop/CLI
        // session wrapper: neither caller may approve inconsistent WAV metadata.
        if let Mutation::SelectTake{take_id,..}|Mutation::ReviewTake{take_id,..}=&command {
            let take=self.state.takes.iter().find(|t|&t.id==take_id).ok_or_else(||error("NOT_FOUND","Take not found."))?;
            let path=self.take_path(take_id)?;
            let mut measured=audio::inspect(&path)?;
            measured.relative_path=take.audio.relative_path.clone();
            require(measured==take.audio,"MEDIA_CORRUPT","Retained audio bytes or metadata differ; selection or review was not saved.")?;
        }
        self.mutate(expected,"edit",|s| {
            match command {
                Mutation::AddLines{script,..}=> {
                    require(script.schema_version=="speech-script/0.1","UNKNOWN_VERSION","Unsupported script format.")?;
                    require(!script.lines.is_empty()&&script.lines.len()+s.lines.len()<=1000,"LIMIT_EXCEEDED","Import between 1 and 1,000 total lines.")?;
                    for input in script.lines {
                        validate::text(&input.text,4000)?;validate::text(&input.speaker,100)?;validate::text(&input.scene,120)?;validate::language(&input.language)?;
                        let speaker_id=if let Some(speaker)=s.speakers.iter().find(|r|r.name==input.speaker) {speaker.id.clone()} else {
                            require(s.speakers.len()<16,"LIMIT_EXCEEDED","A project supports at most 16 speakers.")?;
                            let id=util::id();s.speakers.push(Speaker{id:id.clone(),name:input.speaker});id
                        };
                        let id=util::id();let revision=LineRevision{id:util::id(),line_id:id.clone(),prepared_text:input.text.clone(),text:input.text,language:input.language,profile_id:None,profile_revision:None,source:input.source,created_at:util::now()};
                        s.lines.push(Line{id,scene:input.scene,position:s.lines.len() as u32,speaker_id,current_revision_id:revision.id.clone(),selected_take_id:None});s.line_revisions.push(revision);
                    }
                }
                Mutation::ReviseLine{line_id,text,prepared_text,language,profile_id,..}=> {
                    validate::text(&text,4000)?;validate::text(&prepared_text,4000)?;validate::language(&language)?;
                    let old=current_revision(s,&line_id)?.clone();
                    let profile_revision=match &profile_id {Some(id)=>Some(s.profiles.iter().find(|p|p.id==*id).ok_or_else(||error("NOT_FOUND","Voice profile not found."))?.revision),None=>None};
                    // A revision ID changes only for speech-affecting changes.
                    if old.text==text&&old.prepared_text==prepared_text&&old.language==language&&old.profile_id==profile_id {return Ok(());}
                    let revision=LineRevision{id:util::id(),line_id:line_id.clone(),text,prepared_text,language,profile_id,profile_revision,source:old.source,created_at:util::now()};
                    let line=s.lines.iter_mut().find(|l|l.id==line_id).ok_or_else(||error("NOT_FOUND","Line not found."))?;
                    line.current_revision_id=revision.id.clone();line.selected_take_id=None;s.line_revisions.push(revision);
                }
                Mutation::AddProfile{name,voice_key,voice_label,language,rate,volume,..}=> {
                    let p=VoiceProfile{id:util::id(),revision:1,name,voice_key,voice_label,backend:"sapi".into(),language,rate,volume};validate::profile(&p)?;
                    require(s.profiles.len()<256,"LIMIT_EXCEEDED","Too many voice profiles.")?;s.profiles.push(p);
                }
                Mutation::SelectTake{take_id,..}=> {
                    let take=s.takes.iter().find(|t|t.id==take_id).ok_or_else(||error("NOT_FOUND","Take not found."))?;
                    require(current_take(s,take),"STALE_TAKE","This take belongs to an earlier line revision.")?;
                    let line_id=take.line_id.clone();s.lines.iter_mut().find(|l|l.id==line_id).ok_or_else(||error("NOT_FOUND","Line missing."))?.selected_take_id=Some(take_id);
                }
                Mutation::ReviewTake{take_id,scope,decision,actor,notes,..}=> {
                    require(["listening","rights"].contains(&scope.as_str())&&["approve","reject"].contains(&decision.as_str()),"INVALID_INPUT","Choose an explicit review scope and decision.")?;
                    validate::text(&actor,100)?;require(notes.chars().count()<=2000,"LIMIT_EXCEEDED","Review note is too long.")?;
                    let t=s.takes.iter().find(|t|t.id==take_id).ok_or_else(||error("NOT_FOUND","Take not found."))?;
                    require(current_take(s,t),"STALE_TAKE","Historical takes cannot gain current approval.")?;
                    s.reviews.push(Review{id:util::id(),take_id,scope,decision,actor,basis:"owner_attested".into(),notes,audio_sha256:t.audio.sha256.clone(),created_at:util::now()});
                }
                Mutation::RenameProject{title,..}=> {
                    validate::text(&title,120)?;
                    require(title.trim()!=s.project.title.trim(),"INVALID_INPUT","Choose a different project title.")?;
                    s.project.title=title;
                }
            }Ok(())
        })?;Ok(self.state.clone())
    }

    fn retain_audio(&self,source:&Path)->Result<AudioInfo> {
        let before=audio::inspect(source)?;
        let stage=self.root.join("staging").join(util::id());fs::create_dir(&stage)?;
        let staged=stage.join("original.wav");let mut input=File::open(source)?;
        let mut output=OpenOptions::new().write(true).create_new(true).open(&staged)?;
        std::io::copy(&mut (&mut input).take(audio::MAX_AUDIO_BYTES+1),&mut output)?;output.sync_all()?;drop(output);
        let mut measured=audio::inspect(&staged)?;
        require(measured.sha256==before.sha256,"INPUT_CHANGED","The recording changed while importing.")?;
        let relative=format!("media/sha256/{}/{}.wav",&measured.sha256[..2],measured.sha256);
        let dest=util::contained(&self.root,&relative)?;
        fs::create_dir_all(dest.parent().ok_or_else(||error("PATH_REJECTED","Missing media parent."))?)?;
        match fs::hard_link(&staged,&dest) {
            Ok(())=>{},
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{require(util::hash_file(&dest,audio::MAX_AUDIO_BYTES)?.0==measured.sha256,"MEDIA_CORRUPT","Existing content-addressed audio does not match its name.")?;},
            Err(e)=>return Err(e.into()),
        }
        // These two paths were allocated by this exact import. No user originals are deleted.
        fs::remove_file(&staged)?;fs::remove_dir(&stage)?;
        measured.relative_path=relative;Ok(measured)
    }
    pub fn import_take(&mut self,expected:u32,line_id:&str,source:&Path,note:&str)->Result<Take> {
        require(expected==self.state.project.revision,"REVISION_CONFLICT","Refresh before importing.")?;
        require(note.chars().count()<=2000,"LIMIT_EXCEEDED","Source note is too long.")?;
        let revision=current_revision(&self.state,line_id)?.clone();
        let profile=revision.profile_id.as_ref().and_then(|id|self.state.profiles.iter().find(|p|&p.id==id)).cloned();
        let audio=self.retain_audio(source)?;
        let take=Take{id:util::id(),line_id:line_id.into(),line_revision_id:revision.id.clone(),input_fingerprint:fingerprint(&revision,profile.as_ref())?,profile,origin:"recording".into(),source_note:note.into(),audio,created_at:util::now(),job_id:None};
        self.mutate(expected,"import_take",|s|{s.takes.push(take.clone());Ok(())})?;Ok(take)
    }
    pub fn plan_job(&self,line_id:&str,request_id:&str,timeout:u32)->Result<JobPlan> {
        plan_job(&self.state,line_id,request_id,timeout)
    }
    pub fn begin_job(&mut self,plan:&JobPlan)->Result<(Job,bool)> {
        require(plan.schema_version=="speech-job/0.1"&&plan.project_id==self.state.project.id&&plan.replica_id==self.state.project.replica_id,"STALE_PLAN","Job plan targets another project or replica.")?;
        let digest=util::hash_value(plan)?;
        if let Some(job)=self.state.jobs.iter().find(|j|j.request_id==plan.request_id) {
            require(job.payload_sha256==digest,"REQUEST_CONFLICT","This request ID was already used with different inputs.")?;
            return Ok((job.clone(),false));
        }
        require(plan.expected_revision==self.state.project.revision,"STALE_PLAN","Review a new plan after project edits.")?;
        let expected=self.plan_job(&plan.line_id,&plan.request_id,plan.timeout_seconds)?;
        require(&expected==plan,"STALE_PLAN","Plan content differs from actual source/voice settings.")?;
        require(!self.state.jobs.iter().any(|j|j.status=="running"||j.status=="validating"),"PROJECT_BUSY","Another synthesis job is active.")?;
        let at=util::now();let job=Job{id:util::id(),request_id:plan.request_id.clone(),payload_sha256:digest,line_id:plan.line_id.clone(),line_revision_id:plan.line_revision_id.clone(),input_fingerprint:plan.input_fingerprint.clone(),profile:plan.profile.clone(),effective_text:plan.effective_text.clone(),status:"running".into(),created_at:at.clone(),updated_at:at,timeout_seconds:plan.timeout_seconds,take_id:None,error_code:None};
        self.mutate(plan.expected_revision,"start_job",|s|{s.jobs.push(job.clone());Ok(())})?;Ok((job,true))
    }
    pub fn fail_job(&mut self,id:&str,code:&str)->Result<()> {
        let revision=self.state.project.revision;
        self.mutate(revision,"finish_failed_job",|s|{
            let j=s.jobs.iter_mut().find(|j|j.id==id).ok_or_else(||error("NOT_FOUND","Job not found."))?;
            require(j.status=="running"||j.status=="validating","INVALID_INPUT","Job is already terminal.")?;
            j.status=if code=="CANCELLED" {"cancelled"} else {"failed"}.into();j.error_code=Some(code.into());j.updated_at=util::now();Ok(())
        })
    }
    pub fn finish_job(&mut self,id:&str,source:&Path,cancelled:&std::sync::atomic::AtomicBool)->Result<Job> {
        use std::sync::atomic::Ordering;
        require(!cancelled.load(Ordering::SeqCst),"CANCELLED","Generation was cancelled; no take was committed.")?;
        let job=self.state.jobs.iter().find(|j|j.id==id).cloned().ok_or_else(||error("NOT_FOUND","Job not found."))?;
        require(job.status=="running","INVALID_INPUT","Job is not running.")?;
        let rev=self.state.project.revision;
        self.mutate(rev,"validate_job",|s|{let j=s.jobs.iter_mut().find(|j|j.id==id).ok_or_else(||error("NOT_FOUND","Job not found."))?;j.status="validating".into();j.updated_at=util::now();Ok(())})?;
        let audio=self.retain_audio(source)?;
        require(!audio.silent,"SILENT_OUTPUT","The backend produced silent audio; it is not a speech take.")?;
        require(!cancelled.load(Ordering::SeqCst),"CANCELLED","Cancelled during validation; retained staging audio is not approved.")?;
        let t=Take{id:util::id(),line_id:job.line_id.clone(),line_revision_id:job.line_revision_id.clone(),input_fingerprint:job.input_fingerprint.clone(),profile:Some(job.profile.clone()),origin:"generated".into(),source_note:"Windows SAPI; exact voice binding rechecked in worker. Performance quality not inferred.".into(),audio,created_at:util::now(),job_id:Some(job.id.clone())};
        let rev=self.state.project.revision;
        self.mutate(rev,"commit_take",|s|{s.takes.push(t.clone());let j=s.jobs.iter_mut().find(|j|j.id==id).ok_or_else(||error("NOT_FOUND","Job not found."))?;j.status="succeeded".into();j.take_id=Some(t.id.clone());j.updated_at=util::now();Ok(())})?;
        self.state.jobs.iter().find(|j|j.id==id).cloned().ok_or_else(||error("NOT_FOUND","Job not found."))
    }
}
