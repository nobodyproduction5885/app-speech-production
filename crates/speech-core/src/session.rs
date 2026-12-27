//! Shared application facade for native commands and CLI. No frontend business rules.
use crate::{backend,error::{error,require,Result},exports,model::*,service::Mutation,storage::Project};
use std::{path::{Path,PathBuf},sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}}};

pub struct Session { project:Mutex<Option<Project>>,running:AtomicBool,batching:AtomicBool,pub cancel:Arc<AtomicBool> }
impl Default for Session {fn default()->Self{Self::new()}}
struct RunGuard<'a>(&'a AtomicBool);
impl Drop for RunGuard<'_>{fn drop(&mut self){self.0.store(false,Ordering::SeqCst);}}
impl Session {
    pub fn new()->Self {Self{project:Mutex::new(None),running:AtomicBool::new(false),batching:AtomicBool::new(false),cancel:Arc::new(AtomicBool::new(false))}}
    fn lock(&self)->Result<std::sync::MutexGuard<'_,Option<Project>>> {self.project.lock().map_err(|_|error("INTERNAL_STATE","Session lock is poisoned. Close and reopen the application."))}
    fn with<T>(&self,f:impl FnOnce(&mut Project)->Result<T>)->Result<T> {let mut guard=self.lock()?;let p=guard.as_mut().ok_or_else(||error("NO_PROJECT","Open or create a project first."))?;f(p)}
    pub fn open(&self,path:&Path)->Result<ProjectState> {
        let mut guard=self.lock()?;require(!self.is_running(),"PROJECT_BUSY","Cancel and wait for generation before switching projects.")?;
        require(guard.is_none(),"PROJECT_BUSY","Close the current project before opening another.")?;let project=Project::open(path)?;let view=project.state.clone();*guard=Some(project);Ok(view)
    }
    pub fn create(&self,path:&Path,title:&str,language:&str)->Result<ProjectState> {
        let mut guard=self.lock()?;require(guard.is_none()&&!self.is_running(),"PROJECT_BUSY","Close the current project first.")?;
        let p=Project::create(path,title,language)?;let view=p.state.clone();*guard=Some(p);Ok(view)
    }
    pub fn close(&self)->Result<()> {let mut guard=self.lock()?;require(!self.is_running(),"PROJECT_BUSY","Generation is active. Cancel, wait for its outcome, then close.")?;*guard=None;Ok(())}
    pub fn snapshot(&self)->Result<ProjectState>{self.with(|p|Ok(p.state.clone()))}
    pub fn apply(&self,cmd:Mutation)->Result<ProjectState> {
        // Project::apply owns the exact audio/review invariant for all callers.
        self.with(|p|p.apply(cmd))
    }
    pub fn import_take(&self,expected:u32,line:&str,path:&Path,note:&str)->Result<Take>{self.with(|p|p.import_take(expected,line,path,note))}
    pub fn plan(&self,line:&str,request:&str,timeout:u32)->Result<JobPlan>{self.with(|p|p.plan_job(line,request,timeout))}
    pub fn run(&self,plan:&JobPlan,runtime:&Path)->Result<Job> {
        require(!self.batching.load(Ordering::SeqCst),"PROJECT_BUSY","A batch is already active.")?;
        self.run_one(plan,runtime,true)
    }
    fn run_one(&self,plan:&JobPlan,runtime:&Path,reset_cancel:bool)->Result<Job> {
        let (job,stage)={let mut guard=self.lock()?;
            // Recheck the batch gate under the same lock used by run_batch.
            require(!reset_cancel||!self.batching.load(Ordering::SeqCst),"PROJECT_BUSY","A batch is already active.")?;
            require(!self.running.load(Ordering::SeqCst),"PROJECT_BUSY","A speech job is already active.")?;
            let p=guard.as_mut().ok_or_else(||error("NO_PROJECT","No open project."))?;let (job,execute)=p.begin_job(plan)?;
            if !execute {return Ok(job);}
            if reset_cancel {self.cancel.store(false,Ordering::SeqCst);}
            self.running.store(true,Ordering::SeqCst);
            let stage=p.root.join("staging").join(&job.id);(job,stage)
        };
        let _guard=RunGuard(&self.running);
        let result=(||{
            std::fs::create_dir(&stage)?;
            let output=backend::render(runtime,&job,&stage,&self.cancel)?;
            self.with(|p|p.finish_job(&job.id,&output,&self.cancel))
        })();
        match result {Ok(job)=>Ok(job),Err(mut failure)=>{
            if self.with(|p|p.fail_job(&job.id,&failure.code)).is_err() {failure.message.push_str(" The final job state also could not be saved; reopen for recovery.");}
            Err(failure)
        }}
    }
    pub fn run_batch(&self,input:&BatchInput,runtime:&Path)->Result<serde_json::Value> {
        require(input.schema_version=="speech-batch/0.1"&&!input.line_ids.is_empty()&&input.line_ids.len()<=100,"INVALID_INPUT","Choose 1–100 explicit line IDs for a batch.")?;
        let targets={let guard=self.lock()?;
            require(!self.is_running(),"PROJECT_BUSY","Generation is already active.")?;
            let p=guard.as_ref().ok_or_else(||error("NO_PROJECT","No open project."))?;
            require(p.state.project.revision==input.expected_revision,"REVISION_CONFLICT","Review this batch against the current revision.")?;
            let mut seen=std::collections::HashSet::new();let mut targets=Vec::new();
            for id in &input.line_ids {require(seen.insert(id),"INVALID_INPUT","Duplicate batch line.")?;let plan=p.plan_job(id,&crate::util::id(),120)?;targets.push((id.clone(),plan.line_revision_id));}
            self.cancel.store(false,Ordering::SeqCst);self.batching.store(true,Ordering::SeqCst);targets
        };
        let _batch=RunGuard(&self.batching);let mut results=Vec::new();let mut completed=0usize;
        for (id,revision) in targets {
            if self.cancel.load(Ordering::SeqCst) {break;}
            let attempt=(||{
                let plan=self.with(|p|{require(crate::service::current_revision(&p.state,&id)?.id==revision,"STALE_PLAN","A batch line changed after approval.")?;p.plan_job(&id,&crate::util::id(),120)})?;
                self.run_one(&plan,runtime,false)
            })();
            match attempt {Ok(job)=>{completed+=1;results.push(serde_json::json!({"line_id":id,"job":job}));},Err(e)=>{results.push(serde_json::json!({"line_id":id,"error":e}));break;}}
        }
        let status=if completed==input.line_ids.len(){"completed"}else if self.cancel.load(Ordering::SeqCst){"cancelled"}else{"partial"};
        Ok(serde_json::json!({"status":status,"requested":input.line_ids.len(),"completed":completed,"results":results,"replay":"not automatic; individual job records retained"}))
    }
    pub fn cancel_job(&self)->bool {let active=self.is_running();if active{self.cancel.store(true,Ordering::SeqCst);}active}
    pub fn is_running(&self)->bool{self.running.load(Ordering::SeqCst)||self.batching.load(Ordering::SeqCst)}
    pub fn audio_path(&self,take:&str)->Result<PathBuf>{self.with(|p|p.take_path(take))}
    pub fn waveform(&self,take:&str)->Result<Vec<f32>> {self.with(|p|crate::audio::peaks(&p.take_path(take)?,240))}
    pub fn export(&self,expected:u32,path:&Path,mode:&str,profile:&str,text:bool)->Result<serde_json::Value>{self.with(|p|p.export(expected,path,mode,profile,text))}
    pub fn backup(&self,path:&Path)->Result<BackupManifest>{self.with(|p|p.backup(path))}
    pub fn restore(&self,source:&Path,dest:&Path)->Result<ProjectState>{let mut guard=self.lock()?;require(guard.is_none()&&!self.is_running(),"PROJECT_BUSY","Close the current project before restore.")?;let p=exports::restore(source,dest)?;let view=p.state.clone();*guard=Some(p);Ok(view)}
    pub fn verify(&self)->Result<serde_json::Value>{self.with(|p|p.verify_media())}
}
impl Drop for Session {fn drop(&mut self){self.cancel.store(true,Ordering::SeqCst);}}
