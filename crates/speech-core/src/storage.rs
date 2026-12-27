use crate::{error::{error, require, Result},model::*,util,validate};
use fs2::FileExt;
use rusqlite::{params,Connection,OpenFlags};
use serde::{de::DeserializeOwned,Serialize};
use std::{fs::{self,File,OpenOptions},path::{Path,PathBuf},time::Duration};

pub struct Project {pub root:PathBuf,pub state:ProjectState,pub(crate) conn:Connection,_lock:File}
const TABLES:[&str;8]=["speakers","profiles","lines","line_revisions","takes","reviews","jobs","exports"];

fn schema(conn:&Connection)->Result<()> {
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; CREATE TABLE project (singleton INTEGER PRIMARY KEY CHECK(singleton=1), revision INTEGER NOT NULL, data TEXT NOT NULL); CREATE TABLE operations (id TEXT PRIMARY KEY, at TEXT NOT NULL, operation TEXT NOT NULL, revision INTEGER NOT NULL); PRAGMA user_version=1;")?;
    for table in TABLES {conn.execute_batch(&format!("CREATE TABLE {table} (id TEXT PRIMARY KEY, data TEXT NOT NULL);"))?;}Ok(())
}
fn read_rows<T:DeserializeOwned>(conn:&Connection,table:&str,total:&mut usize)->Result<Vec<T>> {
    let mut stmt=conn.prepare(&format!("SELECT data FROM {table} ORDER BY rowid"))?;let mut rows=stmt.query([])?;let mut out=Vec::new();
    while let Some(row)=rows.next()? {
        let raw:String=row.get(0)?;*total+=raw.len();require(*total<=util::MAX_JSON as usize&&out.len()<20000,"LIMIT_EXCEEDED","Database content exceeds safe limits.")?;
        out.push(serde_json::from_str(&raw)?);
    }Ok(out)
}
pub(crate) fn read_state(conn:&Connection)->Result<ProjectState> {
    conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
    let version:u32=conn.pragma_query_value(None,"user_version",|r|r.get(0))?;
    require(version==1,"UNKNOWN_VERSION","Unsupported storage version; no migration or reset was performed.")?;
    let (revision,raw):(u32,String)=conn.query_row("SELECT revision,data FROM project WHERE singleton=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let project:ProjectMeta=serde_json::from_str(&raw)?;require(revision==project.revision,"DATABASE_ERROR","Revision records disagree.")?;
    let mut total=raw.len();let s=ProjectState {project,speakers:read_rows(conn,"speakers",&mut total)?,profiles:read_rows(conn,"profiles",&mut total)?,lines:read_rows(conn,"lines",&mut total)?,line_revisions:read_rows(conn,"line_revisions",&mut total)?,takes:read_rows(conn,"takes",&mut total)?,reviews:read_rows(conn,"reviews",&mut total)?,jobs:read_rows(conn,"jobs",&mut total)?,exports:read_rows(conn,"exports",&mut total)?};
    validate::state(&s)?;Ok(s)
}
fn save_rows<T:Serialize>(tx:&rusqlite::Transaction<'_>,table:&str,values:&[T])->Result<()> {
    // All tables and IDs are code-owned. Replacement is inside one SQL transaction;
    // immutable revision history stays in the source-owned arrays, not in a second DB.
    tx.execute(&format!("DELETE FROM {table}"),[])?;
    let mut statement=tx.prepare(&format!("INSERT INTO {table}(id,data) VALUES (?1,?2)"))?;
    for value in values {let v=serde_json::to_value(value)?;let id=v.get("id").and_then(|v|v.as_str()).ok_or_else(||error("INVALID_INPUT","Entity ID is missing."))?;statement.execute(params![id,serde_json::to_string(value)?])?;}Ok(())
}
pub(crate) fn save(conn:&mut Connection,s:&ProjectState,expected:Option<u32>,operation:&str)->Result<()> {
    validate::state(s)?;require(serde_json::to_vec(s)?.len()<=util::MAX_JSON as usize,"LIMIT_EXCEEDED","Project content is too large.")?;
    let tx=conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if let Some(expected)=expected {
        let actual:u32=tx.query_row("SELECT revision FROM project WHERE singleton=1",[],|r|r.get(0))?;
        require(actual==expected,"REVISION_CONFLICT","Project changed on disk. Reopen it before retrying.")?;
    }
    tx.execute("INSERT INTO project(singleton,revision,data) VALUES(1,?1,?2) ON CONFLICT(singleton) DO UPDATE SET revision=excluded.revision,data=excluded.data",params![s.project.revision,serde_json::to_string(&s.project)?])?;
    save_rows(&tx,"speakers",&s.speakers)?;save_rows(&tx,"profiles",&s.profiles)?;save_rows(&tx,"lines",&s.lines)?;save_rows(&tx,"line_revisions",&s.line_revisions)?;
    save_rows(&tx,"takes",&s.takes)?;save_rows(&tx,"reviews",&s.reviews)?;save_rows(&tx,"jobs",&s.jobs)?;save_rows(&tx,"exports",&s.exports)?;
    tx.execute("INSERT INTO operations VALUES(?1,?2,?3,?4)",params![util::id(),util::now(),operation,s.project.revision])?;tx.commit()?;Ok(())
}
fn acquire(root:&Path)->Result<File> {
    util::no_links(&root.join(".session.lock"))?;
    let file=OpenOptions::new().read(true).write(true).create(true).truncate(false).open(root.join(".session.lock"))?;
    file.try_lock_exclusive().map_err(|_|error("PROJECT_BUSY","Another process owns this project. Close it there first; do not delete its lock file."))?;Ok(file)
}
impl Project {
    pub fn create(path:&Path,title:&str,language:&str)->Result<Self> {
        validate::text(title,120)?;validate::language(language)?;let target=util::create_destination(path)?;
        fs::create_dir(&target)?;let root=util::absolute_directory(&target)?;let lock=acquire(&root)?;
        for dir in ["media/sha256","derived/sha256","cache/waveforms","staging"] {fs::create_dir_all(root.join(dir))?;}
        let mut conn=Connection::open(root.join("speech.sqlite"))?;schema(&conn)?;
        let timestamp=util::now();let state=ProjectState{project:ProjectMeta{id:util::id(),replica_id:util::id(),storage_version:1,title:title.into(),language:language.into(),revision:0,created_at:timestamp.clone(),updated_at:timestamp},speakers:vec![],profiles:vec![],lines:vec![],line_revisions:vec![],takes:vec![],reviews:vec![],jobs:vec![],exports:vec![]};
        save(&mut conn,&state,None,"create_project")?;
        util::write_json_new(&root.join("project.json"),&serde_json::json!({"schema_version":"speech-workspace/0.1","project_id":state.project.id,"replica_id":state.project.replica_id,"storage_version":1}))?;
        Ok(Self{root,state,conn,_lock:lock})
    }
    pub fn inspect(path:&Path)->Result<ProjectState> {
        let root=util::absolute_directory(path)?;
        for name in ["speech.sqlite","speech.sqlite-wal","speech.sqlite-shm","project.json"] {util::no_links(&root.join(name))?;}
        require(fs::metadata(root.join("speech.sqlite"))?.len()<=512*1024*1024,"LIMIT_EXCEEDED","Database exceeds the supported size.")?;
        let conn=Connection::open_with_flags(root.join("speech.sqlite"),OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        // Pin all table reads to one SQLite snapshot, even while another process writes.
        conn.execute_batch("BEGIN DEFERRED;")?;
        let state=read_state(&conn)?;
        let marker:serde_json::Value=util::read_json(&root.join("project.json"))?;
        require(marker.get("storage_version").and_then(|x|x.as_u64())==Some(1)&&marker.get("schema_version").and_then(|x|x.as_str())==Some("speech-workspace/0.1")&&marker.get("project_id").and_then(|x|x.as_str())==Some(state.project.id.as_str())&&marker.get("replica_id").and_then(|x|x.as_str())==Some(state.project.replica_id.as_str()),"DATABASE_ERROR","Project marker does not match the database.")?;
        conn.execute_batch("COMMIT;")?;
        Ok(state)
    }
    pub fn open(path:&Path)->Result<Self> {
        // Inspect version and identity without creating lock/WAL files first.
        let _=Self::inspect(path)?;let root=util::absolute_directory(path)?;let lock=acquire(&root)?;
        let conn=Connection::open_with_flags(root.join("speech.sqlite"),OpenFlags::SQLITE_OPEN_READ_WRITE|OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        conn.busy_timeout(Duration::from_secs(2))?;conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
        let state=read_state(&conn)?;let mut project=Self{root,state,conn,_lock:lock};
        if project.state.jobs.iter().any(|j|["running","validating"].contains(&j.status.as_str())) {
            let rev=project.state.project.revision;
            project.mutate(rev,"recover_interrupted",|s| {for j in &mut s.jobs {if ["running","validating"].contains(&j.status.as_str()) {j.status="interrupted".into();j.error_code=Some("OWNER_EXITED".into());j.updated_at=util::now();}} Ok(())})?;
        }
        Ok(project)
    }
    pub fn mutate<T>(&mut self,expected:u32,operation:&str,f:impl FnOnce(&mut ProjectState)->Result<T>)->Result<T> {
        require(expected==self.state.project.revision,"REVISION_CONFLICT","This action used an older project revision. Refresh and review the change.")?;
        let mut next=self.state.clone();let result=f(&mut next)?;
        next.project.revision=expected.checked_add(1).ok_or_else(||error("LIMIT_EXCEEDED","Project revision exhausted."))?;next.project.updated_at=util::now();
        save(&mut self.conn,&next,Some(expected),operation)?;self.state=next;Ok(result)
    }
    pub fn take_path(&self,id:&str)->Result<PathBuf> {
        let t=self.state.takes.iter().find(|t|t.id==id).ok_or_else(||error("NOT_FOUND","Take not found."))?;
        util::contained(&self.root,&t.audio.relative_path)
    }
    pub fn verify_media(&self)->Result<serde_json::Value> {
        verify_state_media(&self.root,&self.state)
    }
    /// Read a consistent snapshot and verify its immutable media without acquiring a
    /// writer, recovering jobs or changing the application revision.
    pub fn verify_readonly(path:&Path)->Result<serde_json::Value> {
        let root=util::absolute_directory(path)?;
        let state=Self::inspect(&root)?;
        verify_state_media(&root,&state)
    }
}
fn verify_state_media(root:&Path,state:&ProjectState)->Result<serde_json::Value> {
    let mut checked=std::collections::HashMap::<String,AudioInfo>::new();
    for take in &state.takes {
        if !checked.contains_key(&take.audio.sha256) {
            let path=util::contained(root,&take.audio.relative_path)?;
            let mut measured=crate::audio::inspect(&path)?;
            measured.relative_path=take.audio.relative_path.clone();
            checked.insert(take.audio.sha256.clone(),measured);
        }
        // Every reference must agree, including two takes sharing the same bytes.
        require(checked.get(&take.audio.sha256)==Some(&take.audio),"MEDIA_CORRUPT","Referenced audio differs from retained metadata.")?;
    }
    Ok(serde_json::json!({"status":"verified","audio_files":checked.len(),"project_revision":state.project.revision,"approval":"not_inferred"}))
}
