use crate::{error::{error,require,Result},model::{Job,Voice},util};
use serde::Deserialize;
use std::{path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering},time::{Duration,Instant}};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeManifest {schema_version:String,product_version:String,source_sha256:String,worker_sha256:String}

pub fn worker_path(runtime:&Path)->Result<PathBuf> {
    let root=util::absolute_directory(runtime)?;
    let manifest:RuntimeManifest=util::read_json(&root.join("native-runtime.json"))?;
    require(manifest.schema_version=="speech-native-runtime/0.1"&&manifest.product_version==env!("CARGO_PKG_VERSION")&&util::valid_hash(&manifest.source_sha256)&&util::valid_hash(&manifest.worker_sha256),"WORKER_IDENTITY","The native runtime manifest is incompatible.")?;
    let filename=if cfg!(windows){"speech-sapi-worker.exe"}else{"speech-sapi-worker"};let path=root.join(filename);
    require(util::hash_file(&path,128*1024*1024)?.0==manifest.worker_sha256,"WORKER_IDENTITY","The speech worker bytes do not match the installed manifest.")?;
    Ok(path)
}
fn invoke(runtime:&Path,request:&serde_json::Value,cancel:&AtomicBool,cancel_path:Option<&Path>,timeout:u32)->Result<serde_json::Value> {
    require(cfg!(windows),"BACKEND_UNAVAILABLE","Windows SAPI synthesis is not available on this platform. WAV import and export remain available.")?;
    require(!cancel.load(Ordering::SeqCst),"CANCELLED","Operation cancelled before launch.")?;
    let path=worker_path(runtime)?;let data=serde_json::to_vec(request)?;require(data.len()<=32768,"LIMIT_EXCEEDED","Worker request is too large.")?;
    let mut child=speech_native::Process::start(&path,&data).map_err(|_|error("WORKER_START_FAILED","The registered worker could not be started with verified process containment."))?;
    let started=Instant::now();let mut output=Vec::new();let mut cancellation_started=None;
    loop {
        let cancelling=cancel.load(Ordering::SeqCst);let timed_out=started.elapsed()>Duration::from_secs(u64::from(timeout));
        if cancelling||timed_out {
            if cancellation_started.is_none() {
                cancellation_started=Some(Instant::now());
                if let Some(path)=cancel_path {let _=util::write_new(path,b"cancel\n");}
            }
            if cancellation_started.is_some_and(|t:Instant|t.elapsed()>Duration::from_secs(2)) {
                child.terminate().map_err(|_|error("OUTCOME_UNKNOWN","Worker termination could not be verified. Retain the project staging evidence."))?;
                return Err(error(if cancelling {"CANCELLED"} else {"TIMEOUT"},"The owned worker was stopped. Partial audio was not adopted."));
            }
        }
        if let Some(exit)=child.poll(&mut output).map_err(|_|error("WORKER_IO","The worker response pipe failed."))? {
            require(output.len()<=262144,"LIMIT_EXCEEDED","Worker output exceeded the response limit.")?;
            if cancelling {return Err(error("CANCELLED","The worker stopped after cancellation; output was not adopted."));}
            if timed_out {return Err(error("TIMEOUT","The worker exceeded its deadline; output was not adopted."));}
            let value:serde_json::Value=serde_json::from_slice(&output)?;
            require(value.get("schema_version").and_then(|v|v.as_str())==Some("speech-worker/0.1"),"WORKER_PROTOCOL","Unexpected worker protocol version.")?;
            if exit!=0||value.get("status").and_then(|v|v.as_str())!=Some("ok") {
                let c=value.get("code").and_then(|v|v.as_str()).unwrap_or("WORKER_FAILED");
                let allowed=["VOICE_UNAVAILABLE","BACKEND_UNAVAILABLE","UNSUPPORTED","CANCELLED","TIMEOUT","IO_ERROR","SAPI_RENDER_FAILED","INVALID_INPUT","PATH_REJECTED"];
                return Err(error(if allowed.contains(&c){c}else{"WORKER_FAILED"},"Speech generation failed. No fallback voice or provider was used."));
            }
            return value.get("result").cloned().ok_or_else(||error("WORKER_PROTOCOL","Missing worker result."));
        }
        require(output.len()<=262144,"LIMIT_EXCEEDED","Worker response exceeded its limit.")?;
        std::thread::sleep(Duration::from_millis(20));
    }
}
pub fn voices(runtime:&Path)->Result<Vec<Voice>> {
    let result=invoke(runtime,&serde_json::json!({"schema_version":"speech-worker/0.1","operation":"voices"}),&AtomicBool::new(false),None,15)?;
    let voices:Vec<Voice>=serde_json::from_value(result.get("voices").cloned().ok_or_else(||error("WORKER_PROTOCOL","Missing voice inventory."))?)?;
    require(voices.len()<=256&&voices.iter().all(|v|util::valid_hash(&v.key)&&v.backend=="sapi"),"WORKER_PROTOCOL","Invalid voice inventory.")?;Ok(voices)
}
pub fn render(runtime:&Path,job:&Job,stage:&Path,cancel:&AtomicBool)->Result<PathBuf> {
    util::no_links(stage)?;
    let output=stage.join("render.wav");let cancellation=stage.join("cancel.flag");
    let result=invoke(runtime,&serde_json::json!({"schema_version":"speech-worker/0.1","operation":"render","voice_key":job.profile.voice_key,"language":job.profile.language,"text":job.effective_text,"rate":job.profile.rate,"volume":job.profile.volume,"timeout_seconds":job.timeout_seconds,"output_path":output,"cancel_path":cancellation}),cancel,Some(&cancellation),job.timeout_seconds)?;
    require(result.get("voice_key").and_then(|v|v.as_str())==Some(job.profile.voice_key.as_str())&&result.get("rate").and_then(|v|v.as_i64())==Some(i64::from(job.profile.rate))&&result.get("volume").and_then(|v|v.as_u64())==Some(u64::from(job.profile.volume)),"WORKER_PROTOCOL","Applied voice/settings did not match the request.")?;
    Ok(output)
}
