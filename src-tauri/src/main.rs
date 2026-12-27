#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use speech_core::{error::{error, require, Result}, model::*, service::Mutation, util, Session};
use std::{path::PathBuf,sync::Arc};
use tauri::Manager;
mod media;

fn native_error() -> ErrorInfo { error("HOST_TASK_FAILED", "The native operation could not finish. Existing project data was preserved.") }
fn cancelled_dialog() -> ErrorInfo { error("DIALOG_CANCELLED", "No destination or source was selected. Nothing was changed.") }
fn selected_folder(title:&str)->Result<PathBuf> { rfd::FileDialog::new().set_title(title).pick_folder().ok_or_else(cancelled_dialog) }
fn new_folder(title:&str,name:&str)->Result<PathBuf>{
    util::safe_relative(name)?;
    require(!name.contains('/'),"PATH_REJECTED","Use a folder name, not a path.")?;
    Ok(selected_folder(title)?.join(name))
}
fn runtime_dir(app:&tauri::AppHandle)->Result<PathBuf>{
    if cfg!(debug_assertions) {return Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().ok_or_else(native_error)?.join("build/native-runtime"));}
    app.path().resource_dir().map(|p|p.join("native-runtime")).map_err(|_|error("RUNTIME_UNAVAILABLE","Cannot locate the installed native runtime."))
}

#[tauri::command]
async fn project_create(session:tauri::State<'_,Arc<Session>>,name:String,title:String,language:String)->Result<ProjectState>{
    let s=session.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{let path=new_folder("Choose a parent folder for the new project",&name)?;s.create(&path,&title,&language)}).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn project_open(session:tauri::State<'_,Arc<Session>>)->Result<ProjectState>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||s.open(&selected_folder("Open a Speech Production project")?)).await.map_err(|_|native_error())?
}
#[tauri::command]
fn project_close(session:tauri::State<'_,Arc<Session>>)->Result<()> {session.close()}
#[tauri::command]
fn project_snapshot(session:tauri::State<'_,Arc<Session>>)->Result<ProjectState> {session.snapshot()}
#[tauri::command]
async fn project_apply(session:tauri::State<'_,Arc<Session>>,command:Mutation)->Result<ProjectState> {
    let s=session.inner().clone();
    tauri::async_runtime::spawn_blocking(move||s.apply(command)).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn script_import(session:tauri::State<'_,Arc<Session>>,expected_revision:u32)->Result<ProjectState>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||{
        let path=rfd::FileDialog::new().set_title("Import speech-script/0.1 JSON").add_filter("Speech script JSON",&["json"]).pick_file().ok_or_else(cancelled_dialog)?;
        let script:ScriptInput=util::read_json(&path)?;s.apply(Mutation::AddLines{expected_revision,script})
    }).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn take_import(session:tauri::State<'_,Arc<Session>>,expected_revision:u32,line_id:String,note:String)->Result<Take>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||{
        let path=rfd::FileDialog::new().set_title("Import an original recorded WAV").add_filter("PCM WAV",&["wav"]).pick_file().ok_or_else(cancelled_dialog)?;
        s.import_take(expected_revision,&line_id,&path,&note)
    }).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn voice_inventory(app:tauri::AppHandle)->Result<Vec<Voice>>{
    let path=runtime_dir(&app)?;tauri::async_runtime::spawn_blocking(move||speech_core::backend::voices(&path)).await.map_err(|_|native_error())?
}
#[tauri::command]
fn speech_plan(session:tauri::State<'_,Arc<Session>>,line_id:String,request_id:String,timeout_seconds:u32)->Result<JobPlan>{session.plan(&line_id,&request_id,timeout_seconds)}
#[tauri::command]
async fn speech_generate(app:tauri::AppHandle,session:tauri::State<'_,Arc<Session>>,plan:JobPlan)->Result<Job>{
    let s=session.inner().clone();let runtime=runtime_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move||s.run(&plan,&runtime)).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn speech_batch(app:tauri::AppHandle,session:tauri::State<'_,Arc<Session>>,input:BatchInput)->Result<serde_json::Value>{let s=session.inner().clone();let runtime=runtime_dir(&app)?;tauri::async_runtime::spawn_blocking(move||s.run_batch(&input,&runtime)).await.map_err(|_|native_error())?}
#[tauri::command]
fn speech_cancel(session:tauri::State<'_,Arc<Session>>)->bool {session.cancel_job()}
#[tauri::command]
async fn take_waveform(session:tauri::State<'_,Arc<Session>>,take_id:String)->Result<Vec<f32>>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||s.waveform(&take_id)).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn project_export(session:tauri::State<'_,Arc<Session>>,expected_revision:u32,name:String,mode:String,profile:String,include_text:bool)->Result<serde_json::Value>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||{
        let dest=new_folder("Choose a parent folder for a NEW audio delivery",&name)?;s.export(expected_revision,&dest,&mode,&profile,include_text)
    }).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn project_backup(session:tauri::State<'_,Arc<Session>>,name:String)->Result<BackupManifest>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||s.backup(&new_folder("Choose a parent folder for a NEW backup",&name)?)).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn project_restore(session:tauri::State<'_,Arc<Session>>,name:String)->Result<ProjectState>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||{
        let src=selected_folder("Select a verified Speech Production backup")?;let dest=new_folder("Choose a parent folder for the restored project",&name)?;s.restore(&src,&dest)
    }).await.map_err(|_|native_error())?
}
#[tauri::command]
async fn project_verify(session:tauri::State<'_,Arc<Session>>)->Result<serde_json::Value>{
    let s=session.inner().clone();tauri::async_runtime::spawn_blocking(move||s.verify()).await.map_err(|_|native_error())?
}

fn main(){
    let session=Arc::new(Session::new());
    tauri::Builder::default().manage(session)
      .invoke_handler(tauri::generate_handler![project_create,project_open,project_close,project_snapshot,project_apply,script_import,take_import,voice_inventory,speech_plan,speech_generate,speech_batch,speech_cancel,take_waveform,project_export,project_backup,project_restore,project_verify])
      .register_uri_scheme_protocol("speech-audio",|context,request|{
          let state=context.app_handle().state::<Arc<Session>>();media::response(state.inner(),&request)
      })
      .on_window_event(|window,event|{
          if let tauri::WindowEvent::CloseRequested{api,..}=event {
              let session=window.state::<Arc<Session>>();
              if session.is_running(){session.cancel_job();api.prevent_close();}
          }
      })
      .run(tauri::generate_context!()).expect("Speech Production could not start");
}
