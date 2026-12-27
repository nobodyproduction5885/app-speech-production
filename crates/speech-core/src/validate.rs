use crate::{error::{error,require,Result},model::*,util};
use std::collections::{HashMap,HashSet};
pub fn text(value:&str,max:usize)->Result<()> {
    require(!value.trim().is_empty()&&value.chars().count()<=max&&!value.contains('\0'),"INVALID_INPUT","Text must be nonempty, bounded and contain no NUL characters.")
}
pub fn language(value:&str)->Result<()> {
    require((2..=35).contains(&value.len())&&value.split('-').all(|x|!x.is_empty()&&x.chars().all(|c|c.is_ascii_alphanumeric())),"INVALID_INPUT","Use a bounded language tag such as en-US.")
}
pub fn profile(p:&VoiceProfile)->Result<()> {
    require(util::valid_id(&p.id)&&p.revision>0&&util::valid_hash(&p.voice_key),"INVALID_INPUT","Voice profile identity is invalid.")?;
    text(&p.name,100)?;text(&p.voice_label,200)?;language(&p.language)?;
    require(p.backend=="sapi"&&(-10..=10).contains(&p.rate)&&(1..=100).contains(&p.volume),"UNSUPPORTED","Only installed SAPI voices with rate -10..10 and volume 1..100 are supported.")
}
fn unique<'a>(items:impl Iterator<Item=&'a str>)->Result<()> {
    let mut seen=HashSet::new();
    for item in items {require(util::valid_id(item)&&seen.insert(item),"INVALID_INPUT","Invalid or duplicate entity identity.")?;} Ok(())
}
pub fn state(s:&ProjectState)->Result<()> {
    require(s.project.storage_version==1,"UNKNOWN_VERSION","This application cannot open this project version.")?;
    require(util::valid_id(&s.project.id)&&util::valid_id(&s.project.replica_id),"INVALID_INPUT","Invalid project identity.")?;
    text(&s.project.title,120)?;language(&s.project.language)?;
    require(s.lines.len()<=1000&&s.speakers.len()<=16&&s.profiles.len()<=256&&s.takes.len()<=10000&&s.line_revisions.len()<=20000&&s.reviews.len()<=20000&&s.jobs.len()<=10000&&s.exports.len()<=2000,"LIMIT_EXCEEDED","Project exceeds the supported record limits.")?;
    unique(s.speakers.iter().map(|x|x.id.as_str()))?;unique(s.profiles.iter().map(|x|x.id.as_str()))?;
    unique(s.lines.iter().map(|x|x.id.as_str()))?;unique(s.line_revisions.iter().map(|x|x.id.as_str()))?;
    unique(s.takes.iter().map(|x|x.id.as_str()))?;unique(s.reviews.iter().map(|x|x.id.as_str()))?;
    unique(s.jobs.iter().map(|x|x.id.as_str()))?;unique(s.exports.iter().map(|x|x.id.as_str()))?;
    let lines:HashMap<_,_>=s.lines.iter().map(|x|(&x.id,x)).collect();
    let revs:HashMap<_,_>=s.line_revisions.iter().map(|x|(&x.id,x)).collect();
    let profiles:HashMap<_,_>=s.profiles.iter().map(|x|(&x.id,x)).collect();
    let takes:HashMap<_,_>=s.takes.iter().map(|x|(&x.id,x)).collect();
    let jobs:HashMap<_,_>=s.jobs.iter().map(|x|(&x.id,x)).collect();
    for p in &s.profiles {profile(p)?;}
    for r in &s.speakers {text(&r.name,100)?;}
    for r in &s.line_revisions {
        text(&r.text,4000)?;text(&r.prepared_text,4000)?;language(&r.language)?;
        require(lines.contains_key(&r.line_id),"INVALID_INPUT","Line history has a dangling reference.")?;
        if let Some(p)=&r.profile_id {require(profiles.get(p).is_some_and(|v|Some(v.revision)==r.profile_revision),"INVALID_INPUT","Unknown voice-profile revision.")?;}
        else {require(r.profile_revision.is_none(),"INVALID_INPUT","Unexpected voice revision.")?;}
        if let Some(src)=&r.source {text(&src.system,100)?;text(&src.document_id,256)?;text(&src.revision,256)?;text(&src.line_id,256)?;require(util::valid_hash(&src.sha256),"INVALID_INPUT","Invalid external source digest.")?;}
    }
    for l in &s.lines {
        text(&l.scene,120)?;
        require(s.speakers.iter().any(|r|r.id==l.speaker_id)&&revs.get(&l.current_revision_id).is_some_and(|r|r.line_id==l.id),"INVALID_INPUT","Line references are inconsistent.")?;
        if let Some(t)=&l.selected_take_id {require(takes.get(t).is_some_and(|t|t.line_id==l.id),"INVALID_INPUT","Selected take belongs to another line.")?;}
    }
    for t in &s.takes {
        require(revs.get(&t.line_revision_id).is_some_and(|r|r.line_id==t.line_id)&&util::valid_hash(&t.input_fingerprint),"INVALID_INPUT","Take source is inconsistent.")?;
        require(t.origin=="generated"||t.origin=="recording","INVALID_INPUT","Unknown take origin.")?;
        let revision=revs.get(&t.line_revision_id).ok_or_else(||error("INVALID_INPUT","Take revision is missing."))?;
        let expected_profile=revision.profile_id.as_ref().and_then(|id|profiles.get(id)).copied();
        require(t.profile.as_ref()==expected_profile&&t.input_fingerprint==crate::service::fingerprint(revision,expected_profile)?,"INVALID_INPUT","Take fingerprint or voice snapshot does not match its source revision.")?;
        require(t.source_note.chars().count()<=2000,"LIMIT_EXCEEDED","Take source note is too long.")?;
        if t.origin=="generated" {
            let job=t.job_id.as_ref().and_then(|id|jobs.get(id)).ok_or_else(||error("INVALID_INPUT","Generated take has no producing job."))?;
            require(job.status=="succeeded"&&job.take_id.as_ref()==Some(&t.id)&&job.line_id==t.line_id&&job.line_revision_id==t.line_revision_id&&job.input_fingerprint==t.input_fingerprint&&Some(&job.profile)==t.profile.as_ref()&&!t.audio.silent,"INVALID_INPUT","Generated take and job disagree.")?;
        } else {require(t.job_id.is_none(),"INVALID_INPUT","A recording cannot claim a synthesis job.")?;}
        util::safe_relative(&t.audio.relative_path)?;
        require(util::valid_hash(&t.audio.sha256)&&t.audio.relative_path==format!("media/sha256/{}/{}.wav",&t.audio.sha256[..2],t.audio.sha256),"INVALID_INPUT","Invalid content-addressed media reference.")?;
        require(t.audio.frames>0&&t.audio.bytes<=crate::audio::MAX_AUDIO_BYTES&&(16000..=96000).contains(&t.audio.sample_rate)&&(t.audio.channels==1||t.audio.channels==2)&&(t.audio.bits_per_sample==16||t.audio.bits_per_sample==24)&&t.audio.sample_format=="pcm_signed","INVALID_INPUT","Invalid audio metadata.")?;
        require(t.audio.silent==(t.audio.peak==0.0),"INVALID_INPUT","Silence metadata disagrees with measured peak.")?;
        require(t.audio.peak.is_finite()&&t.audio.rms.is_finite()&&t.audio.peak>=0.0&&t.audio.peak<=1.0&&t.audio.rms>=0.0&&t.audio.rms<=1.0,"INVALID_INPUT","Invalid measured audio values.")?;
        require((t.audio.duration_seconds-t.audio.frames as f64/f64::from(t.audio.sample_rate)).abs()<0.000001&&t.audio.duration_seconds<=300.0,"INVALID_INPUT","Inconsistent audio duration.")?;
    }
    for r in &s.reviews {
        require(takes.get(&r.take_id).is_some_and(|t|t.audio.sha256==r.audio_sha256),"INVALID_INPUT","Review audio reference is invalid.")?;
        require(["listening","rights"].contains(&r.scope.as_str())&&["approve","reject"].contains(&r.decision.as_str())&&["owner_attested","imported_history"].contains(&r.basis.as_str()),"INVALID_INPUT","Unknown review state.")?;
        text(&r.actor,100)?;require(r.notes.chars().count()<=2000,"LIMIT_EXCEEDED","Review note is too long.")?;
    }
    let mut requests=HashSet::new();
    for j in &s.jobs {
        require(requests.insert(&j.request_id)&&util::valid_id(&j.request_id)&&util::valid_hash(&j.payload_sha256)&&util::valid_hash(&j.input_fingerprint),"INVALID_INPUT","Job identity is inconsistent.")?;
        require(revs.get(&j.line_revision_id).is_some_and(|r|r.line_id==j.line_id),"INVALID_INPUT","Job source is missing.")?;
        require(["planned","running","validating","succeeded","failed","cancelled","interrupted"].contains(&j.status.as_str()),"INVALID_INPUT","Unknown job state.")?;
        profile(&j.profile)?;text(&j.effective_text,4000)?;
        let revision=revs.get(&j.line_revision_id).ok_or_else(||error("INVALID_INPUT","Job revision is missing."))?;
        let expected_profile=revision.profile_id.as_ref().and_then(|id|profiles.get(id)).copied();
        require(expected_profile==Some(&j.profile)&&j.effective_text==revision.prepared_text&&j.input_fingerprint==crate::service::fingerprint(revision,expected_profile)?,"INVALID_INPUT","Job input disagrees with its recorded source/voice revision.")?;
        if j.status=="succeeded" {require(j.take_id.is_some()&&j.error_code.is_none(),"INVALID_INPUT","Successful job must identify its take without an error.")?;}
        else {require(j.take_id.is_none(),"INVALID_INPUT","An incomplete or failed job cannot own a completed take.")?;}
        if ["planned","running","validating"].contains(&j.status.as_str()) {require(j.error_code.is_none(),"INVALID_INPUT","An active job cannot carry a terminal error.")?;}
        else if j.status!="succeeded" {require(j.error_code.as_ref().is_some_and(|code|!code.is_empty()),"INVALID_INPUT","A failed/interrupted job must retain an error disposition.")?;}
        require((5..=600).contains(&j.timeout_seconds),"INVALID_INPUT","Invalid job timeout.")?;
        if let Some(id)=&j.take_id {require(takes.get(id).is_some_and(|t|t.job_id.as_ref()==Some(&j.id)),"INVALID_INPUT","Job/take relation is invalid.")?;}
    }
    Ok(())
}
