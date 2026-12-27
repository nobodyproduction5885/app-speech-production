use serde::Deserialize;
use sha2::{Digest,Sha256};
use std::io::{Read,Write};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {schema_version:String,operation:String,#[serde(default)]voice_key:String,#[serde(default)]text:String,#[serde(default)]language:String,#[serde(default)]output_path:String,#[serde(default)]cancel_path:String,#[serde(default)]rate:i32,#[serde(default)]volume:u16,#[serde(default)]timeout_seconds:u32}
#[derive(Deserialize)] struct NativeVoice {native_id:String,label:String,language:String}
#[cfg(windows)] mod sapi {
    use super::*;use std::ffi::{CStr,CString,c_char};
    extern "C" {fn nw_sapi_voices(out:*mut *mut c_char)->i32;fn nw_sapi_free(v:*mut c_char);fn nw_sapi_render(voice:*const c_char,text:*const c_char,path:*const c_char,cancel:*const c_char,rate:i32,volume:u16,timeout:u32)->i32;}
    pub fn voices()->std::result::Result<Vec<NativeVoice>, &'static str>{
        let mut out=std::ptr::null_mut();if unsafe{nw_sapi_voices(&mut out)}!=0||out.is_null(){return Err("BACKEND_UNAVAILABLE");}
        let raw=unsafe{CStr::from_ptr(out)}.to_bytes().to_vec();unsafe{nw_sapi_free(out)};
        serde_json::from_slice(&raw).map_err(|_|"WORKER_PROTOCOL")
    }
    pub fn render(r:&Request,id:&str)->std::result::Result<(), &'static str>{
        let id=CString::new(id).map_err(|_|"INVALID_INPUT")?;let text=CString::new(r.text.as_str()).map_err(|_|"INVALID_INPUT")?;let output=CString::new(r.output_path.as_str()).map_err(|_|"INVALID_INPUT")?;let cancel=CString::new(r.cancel_path.as_str()).map_err(|_|"INVALID_INPUT")?;
        let status=unsafe{nw_sapi_render(id.as_ptr(),text.as_ptr(),output.as_ptr(),cancel.as_ptr(),r.rate,r.volume,r.timeout_seconds)};
        match status {0=>Ok(()),1=>Err("INVALID_INPUT"),3=>Err("UNSUPPORTED"),4=>Err("VOICE_UNAVAILABLE"),5=>Err("CANCELLED"),6=>Err("TIMEOUT"),7=>Err("IO_ERROR"),_=>Err("SAPI_RENDER_FAILED")}
    }
}
#[cfg(not(windows))] mod sapi {
    use super::*;
    pub fn voices()->std::result::Result<Vec<NativeVoice>, &'static str>{Err("BACKEND_UNAVAILABLE")}
    pub fn render(_: &Request,_:&str)->std::result::Result<(), &'static str>{Err("BACKEND_UNAVAILABLE")}
}
fn key(id:&str)->String {hex::encode(Sha256::digest(id.as_bytes()))}
fn run(r:Request)->std::result::Result<serde_json::Value,&'static str>{
    if r.schema_version!="speech-worker/0.1" {return Err("UNKNOWN_VERSION");}
    let voices=sapi::voices()?;
    if r.operation=="voices" {return Ok(serde_json::json!({"voices":voices.iter().map(|v|serde_json::json!({"key":key(&v.native_id),"label":v.label,"language":v.language,"backend":"sapi"})).collect::<Vec<_>>()}));}
    if r.operation!="render"||r.text.trim().is_empty()||r.text.chars().count()>4000||r.text.contains('\0')||!(5..=600).contains(&r.timeout_seconds)||!(-10..=10).contains(&r.rate)||!(1..=100).contains(&r.volume) {return Err("INVALID_INPUT");}
    let voice=voices.iter().find(|v|key(&v.native_id)==r.voice_key).ok_or("VOICE_UNAVAILABLE")?;
    if !r.language.eq_ignore_ascii_case(&voice.language) {return Err("UNSUPPORTED");}
    let path=std::path::Path::new(&r.output_path);let cancel=std::path::Path::new(&r.cancel_path);
    if !path.is_absolute()||path.exists()||path.parent()!=cancel.parent()||path.file_name().and_then(|v|v.to_str())!=Some("render.wav")||cancel.file_name().and_then(|v|v.to_str())!=Some("cancel.flag") {return Err("PATH_REJECTED");}
    sapi::render(&r,&voice.native_id)?;
    Ok(serde_json::json!({"voice_key":r.voice_key,"rate":r.rate,"volume":r.volume}))
}
fn main(){
    let mut bytes=Vec::new();let result=std::io::stdin().take(32769).read_to_end(&mut bytes);
    let output=if result.is_err()||bytes.len()>32768 {Err("LIMIT_EXCEEDED")} else {serde_json::from_slice::<Request>(&bytes).map_err(|_|"INVALID_JSON").and_then(run)};
    let success=output.is_ok();let response=match output {Ok(result)=>serde_json::json!({"schema_version":"speech-worker/0.1","status":"ok","result":result}),Err(code)=>serde_json::json!({"schema_version":"speech-worker/0.1","status":"error","code":code})};
    let _=writeln!(std::io::stdout(),"{}",response);if !success {std::process::exit(1);}
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn voice_keys_are_exact(){assert_ne!(key("voice-a"),key("voice-b"));assert_eq!(key("voice-a").len(),64);}
    #[test] fn unknown_version_refused(){let r:Request=serde_json::from_value(serde_json::json!({"schema_version":"future","operation":"voices"})).unwrap();assert_eq!(run(r).unwrap_err(),"UNKNOWN_VERSION");}
    #[test] fn arbitrary_fields_rejected(){assert!(serde_json::from_value::<Request>(serde_json::json!({"schema_version":"speech-worker/0.1","operation":"voices","command":"evil"})).is_err());}
}
