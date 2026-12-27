use crate::error::{error, require, Result};
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::{fs::{self, File, OpenOptions}, io::{Read, Write}, path::{Component, Path, PathBuf}};

pub const MAX_JSON: u64 = 16 * 1024 * 1024;
pub fn id() -> String { uuid::Uuid::new_v4().to_string() }
pub fn now() -> String { chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true) }
pub fn hash(bytes: &[u8]) -> String { hex::encode(Sha256::digest(bytes)) }
pub fn hash_value<T: Serialize>(v: &T) -> Result<String> { Ok(hash(&serde_json::to_vec(v)?)) }
pub fn valid_id(value: &str) -> bool { uuid::Uuid::parse_str(value).is_ok() && value.len()==36 }
pub fn valid_hash(value: &str) -> bool { value.len()==64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) }
pub fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    no_links(path)?;
    let mut f=File::open(path)?;
    require(f.metadata()?.is_file() && f.metadata()?.len()<=limit, "LIMIT_EXCEEDED", "Input is not a regular file within the declared size limit.")?;
    let mut bytes=Vec::new(); (&mut f).take(limit+1).read_to_end(&mut bytes)?;
    require(bytes.len() as u64<=limit,"LIMIT_EXCEEDED","Input grew beyond its allowed size.")?;
    Ok(bytes)
}
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> { Ok(serde_json::from_slice(&read_bounded(path,MAX_JSON)?)?) }
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent)=path.parent() { no_links(parent)?; }
    let mut f=OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?;f.sync_all()?;Ok(())
}
pub fn write_json_new<T: Serialize>(path: &Path,v:&T)->Result<()> { write_new(path,&serde_json::to_vec_pretty(v)?) }
pub fn hash_file(path:&Path,limit:u64)->Result<(String,u64)> {
    no_links(path)?;let mut f=File::open(path)?;let len=f.metadata()?.len();
    require(len<=limit,"LIMIT_EXCEEDED","File exceeds supported limits.")?;
    let mut h=Sha256::new();let mut n=0u64;let mut b=[0u8;65536];
    loop {let r=f.read(&mut b)?;if r==0 {break;}n+=r as u64;require(n<=limit,"LIMIT_EXCEEDED","File grew beyond supported limits.")?;h.update(&b[..r]);}
    require(n==len,"INPUT_CHANGED","The file changed while it was being read.")?;Ok((hex::encode(h.finalize()),n))
}
pub fn no_links(path:&Path)->Result<()> {
    let mut current=PathBuf::new();
    for component in path.components() {
        require(!matches!(component,Component::ParentDir),"PATH_REJECTED","Parent traversal is not allowed.")?;
        current.push(component.as_os_str());
        if let Ok(m)=fs::symlink_metadata(&current) {
            require(!m.file_type().is_symlink(),"PATH_REJECTED","Linked paths are not supported.")?;
            #[cfg(windows)] {
                use std::os::windows::fs::MetadataExt;
                require(m.file_attributes() & 0x400==0,"PATH_REJECTED","Windows reparse paths are not supported.")?;
            }
        }
    } Ok(())
}
pub fn absolute_directory(path:&Path)->Result<PathBuf> {
    require(path.is_absolute(),"PATH_REJECTED","An explicit absolute path is required.")?;
    #[cfg(windows)] {
        use std::path::Prefix;
        if let Some(Component::Prefix(p))=path.components().next() {
            require(matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)),"PATH_REJECTED","Network or device workspaces are unsupported.")?;
        }
    }
    no_links(path)?;let p=fs::canonicalize(path)?;
    require(p.is_dir(),"PATH_REJECTED","An existing local directory is required.")?;Ok(p)
}
pub fn safe_relative(path:&str)->Result<()> {
    require(!path.is_empty()&&path.len()<240&&!path.contains('\\')&&!path.contains(':')&&!path.starts_with('/'),"PATH_REJECTED","Invalid portable file path.")?;
    for c in path.split('/') {
        require(!c.is_empty()&&c!="."&&c!=".."&&!c.ends_with('.')&&!c.ends_with(' ')&&c.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)),"PATH_REJECTED","Invalid portable filename.")?;
        let base=c.split('.').next().unwrap_or("").to_ascii_uppercase();
        require(!["CON","PRN","AUX","NUL","COM1","COM2","COM3","COM4","COM5","COM6","COM7","COM8","COM9","LPT1","LPT2","LPT3","LPT4","LPT5","LPT6","LPT7","LPT8","LPT9"].contains(&base.as_str()),"PATH_REJECTED","Reserved Windows filename.")?;
    } Ok(())
}
pub fn contained(root:&Path,relative:&str)->Result<PathBuf> {
    safe_relative(relative)?;let p=root.join(relative);no_links(&p)?;Ok(p)
}
pub fn create_destination(path:&Path)->Result<PathBuf> {
    require(path.is_absolute()&&!path.exists(),"DESTINATION_EXISTS","Choose a new absolute destination; nothing is overwritten.")?;
    let parent=path.parent().ok_or_else(||error("PATH_REJECTED","Destination needs a parent directory."))?;
    let p=absolute_directory(parent)?;
    let filename=path.file_name().and_then(|s|s.to_str()).ok_or_else(||error("PATH_REJECTED","Invalid destination name."))?;
    require(!filename.is_empty()&&filename!="."&&filename!="..","PATH_REJECTED","Invalid destination name.")?;
    Ok(p.join(filename))
}
