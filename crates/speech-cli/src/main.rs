use clap::{Parser,Subcommand};
use speech_core::{error::{error,require,Result},exports,model::{JobPlan,BatchInput},service::Mutation,storage::Project,util,Session};
use std::{path::{Path,PathBuf},io::Read,sync::atomic::Ordering};
#[derive(Parser)]
#[command(name="nw-speech",version,about="Local speech projects, exact voice takes and verified WAV delivery. No provider downloads.")]
struct Args {
    #[arg(long,global=true)] project:Option<PathBuf>,
    #[arg(long,global=true)] runtime_dir:Option<PathBuf>,
    #[command(subcommand)] command:Command,
}
#[derive(Subcommand)]
enum Command {
    Version,
    Capabilities,
    Doctor,
    Project {#[command(subcommand)] command:ProjectCommand},
    Voices {#[command(subcommand)] command:VoiceCommand},
    /// Execute a typed core mutation from JSON (file or - for stdin).
    Apply {#[arg(long)] input:String},
    Job {#[command(subcommand)] command:JobCommand},
    Take {#[command(subcommand)] command:TakeCommand},
    Export {#[command(subcommand)] command:ExportCommand},
    Verify {#[arg(long)] input:Option<PathBuf>},
}
#[derive(Subcommand)] enum ProjectCommand {
    Create {#[arg(long)] path:PathBuf,#[arg(long)] title:String,#[arg(long,default_value="en-US")] language:String},
    Inspect,
    Backup {#[arg(long)] out:PathBuf},
    Restore {#[arg(long)] input:PathBuf,#[arg(long)] out:PathBuf},
}
#[derive(Subcommand)] enum VoiceCommand {List}
#[derive(Subcommand)] enum JobCommand {
    Plan {#[arg(long)] line:String,#[arg(long)] request_id:Option<String>,#[arg(long,default_value_t=120)] timeout:u32,#[arg(long)] out:PathBuf},
    Run {#[arg(long)] input:String},
    RunBatch {#[arg(long)] input:String},
    Status,
}
#[derive(Subcommand)] enum TakeCommand {
    Import {#[arg(long)] line:String,#[arg(long)] input:PathBuf,#[arg(long,default_value="Owner-supplied recording; text association and rights not inferred.")] note:String,#[arg(long)] expected_revision:u32},
    Inspect {#[arg(long)] id:String},
}
#[derive(Subcommand)] enum ExportCommand {
    Plan {#[arg(long,default_value="delivery")] mode:String},
    Write {#[arg(long)] out:PathBuf,#[arg(long,default_value="delivery")] mode:String,#[arg(long,default_value="pcm16-48k/v1")] profile:String,#[arg(long)] include_text:bool,#[arg(long)] expected_revision:u32},
}
fn read_input<T:serde::de::DeserializeOwned>(input:&str)->Result<T>{
    if input=="-" {let mut bytes=Vec::new();std::io::stdin().take(util::MAX_JSON+1).read_to_end(&mut bytes)?;require(bytes.len() as u64<=util::MAX_JSON,"LIMIT_EXCEEDED","JSON input exceeds the limit.")?;Ok(serde_json::from_slice(&bytes)?)}else{util::read_json(Path::new(input))}
}
fn run(args:Args)->Result<serde_json::Value>{
    let session=Session::new();let cancelled=session.cancel.clone();
    ctrlc::set_handler(move||{cancelled.store(true,Ordering::SeqCst);}).map_err(|_|error("CANCEL_UNAVAILABLE","Unable to register the cancellation handler."))?;
    let runtime=args.runtime_dir.unwrap_or(std::env::current_exe()?.parent().ok_or_else(||error("PATH_REJECTED","Executable has no directory."))?.to_path_buf());
    let project_path=args.project;
    let open=||->Result<()> {session.open(project_path.as_deref().ok_or_else(||error("INVALID_INPUT","Use --project with an explicit project path."))?)?;Ok(())};
    let inspect=||Project::inspect(project_path.as_deref().ok_or_else(||error("INVALID_INPUT","Use --project with an explicit project path."))?);
    let result=match args.command {
        Command::Version=>serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"product":"app-speech-production","core":"rust"}),
        Command::Capabilities=>serde_json::json!({"schema_version":"speech-capabilities/0.1","storage_version":1,"local_only":true,"sapi_platform":cfg!(windows),"installed_voice_availability":"probe with voices list","wav_import":"PCM16/24 mono/stereo 16–96kHz; 300s maximum","delivery_profiles":["pcm16-48k/v1","original/v1"],"max_lines":1000,"max_speakers":16,"hosted_backends":false,"neural_backends":false,"microphone":false,"alignment":"unavailable"}),
        Command::Doctor=>{
            let worker=speech_core::backend::worker_path(&runtime);serde_json::json!({"platform":std::env::consts::OS,"windows_sapi":cfg!(windows),"worker_identity":if worker.is_ok(){"verified"}else{"unavailable"},"worker_error":worker.err(),"models_downloaded":false,"host_changed":false})
        },
        Command::Project{command}=>match command {
            ProjectCommand::Create{path,title,language}=>serde_json::to_value(session.create(&path,&title,&language)?)?,
            ProjectCommand::Inspect=>serde_json::to_value(Project::inspect(project_path.as_deref().ok_or_else(||error("INVALID_INPUT","Use --project."))?)?)?,
            ProjectCommand::Backup{out}=>{open()?;serde_json::to_value(session.backup(&out)?)?},
            ProjectCommand::Restore{input,out}=>serde_json::to_value(session.restore(&input,&out)?)?,
        },
        Command::Voices{command:VoiceCommand::List}=>serde_json::to_value(speech_core::backend::voices(&runtime)?)?,
        Command::Apply{input}=>{open()?;let cmd:Mutation=read_input(&input)?;serde_json::to_value(session.apply(cmd)?)?},
        Command::Job{command}=>{
            match command {
                JobCommand::Plan{line,request_id,timeout,out}=>{let p=speech_core::service::plan_job(&inspect()?,&line,&request_id.unwrap_or_else(util::id),timeout)?;util::write_json_new(&out,&p)?;serde_json::json!({"status":"planned","request_id":p.request_id,"expected_revision":p.expected_revision,"contains_private_text":true})},
                JobCommand::Run{input}=>{open()?;let p:JobPlan=read_input(&input)?;eprintln!("Starting explicit local speech job. Ctrl+C requests cancellation.");let job=session.run(&p,&runtime)?;require(job.status=="succeeded","JOB_NOT_SUCCESSFUL","This request already has a non-successful outcome. Inspect it; use a new request ID for an intentional rerender.")?;serde_json::to_value(job)?},
                JobCommand::RunBatch{input}=>{open()?;let request:BatchInput=read_input(&input)?;let result=session.run_batch(&request,&runtime)?;if result.get("status").and_then(|s|s.as_str())!=Some("completed"){eprintln!("{}",serde_json::json!({"partial_batch":result}));return Err(error("BATCH_INCOMPLETE","Batch did not complete; retained results are on stderr and in project jobs. Nothing was replayed."));}result},
                JobCommand::Status=>serde_json::to_value(inspect()?.jobs)?,
            }
        },
        Command::Take{command}=>{match command {
            TakeCommand::Import{line,input,note,expected_revision}=>{open()?;serde_json::to_value(session.import_take(expected_revision,&line,&input,&note)?)?},
            TakeCommand::Inspect{id}=>{let s=inspect()?;serde_json::to_value(s.takes.iter().find(|t|t.id==id).ok_or_else(||error("NOT_FOUND","Take not found."))?)?},
        }},
        Command::Export{command}=>{match command {
            ExportCommand::Plan{mode}=>{require(mode=="delivery"||mode=="review","INVALID_INPUT","Invalid export mode.")?;let s=inspect()?;let blockers=exports::export_blockers(&s,&mode);serde_json::json!({"mode":mode,"expected_revision":s.project.revision,"blockers":blockers,"will_write":false})},
            ExportCommand::Write{out,mode,profile,include_text,expected_revision}=>{open()?;session.export(expected_revision,&out,&mode,&profile,include_text)?},
        }},
        Command::Verify{input}=>{if let Some(path)=input {if path.join("speech-export.json").is_file(){serde_json::to_value(exports::verify_export(&path)?)?}else{serde_json::to_value(exports::verify_backup(&path)?)?}}else{Project::verify_readonly(project_path.as_deref().ok_or_else(||error("INVALID_INPUT","Use --project."))?)?}},
    };Ok(result)
}
fn main(){let args=Args::parse();match run(args){Ok(result)=>println!("{}",serde_json::json!({"schema_version":"speech-cli-result/0.1","status":"ok","result":result})),Err(e)=>{println!("{}",serde_json::json!({"schema_version":"speech-cli-result/0.1","status":"error","error":e}));std::process::exit(e.exit_code());}}}
