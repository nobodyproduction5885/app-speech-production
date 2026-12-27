//! Windows Job Object lifecycle boundary for the one registered speech worker.
use std::{io,path::Path};
#[cfg(windows)] mod platform {
    use super::*;
    use std::{ffi::c_void,os::windows::ffi::OsStrExt};
    extern "C" {
        fn nw_process_start(path:*const u16,out:*mut *mut c_void)->i32;
        fn nw_process_write(p:*mut c_void,bytes:*const u8,size:u32)->i32;
        fn nw_process_poll(p:*mut c_void,bytes:*mut u8,capacity:u32,length:*mut u32,exit:*mut u32)->i32;
        fn nw_process_terminate(p:*mut c_void)->i32;
        fn nw_process_free(p:*mut c_void);
    }
    pub struct Process(*mut c_void);
    impl Process {
        pub fn start(path:&Path,input:&[u8])->io::Result<Self> {
            if input.len()>32768 {return Err(io::Error::new(io::ErrorKind::InvalidInput,"worker request limit"));}
            let wide:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();let mut ptr=std::ptr::null_mut();
            if unsafe {nw_process_start(wide.as_ptr(),&mut ptr)}!=0 {return Err(io::Error::other("worker containment/launch unavailable"));}
            let process=Self(ptr);
            if unsafe {nw_process_write(ptr,input.as_ptr(),input.len() as u32)}!=0 {return Err(io::Error::other("worker input pipe failed"));}
            Ok(process)
        }
        pub fn poll(&mut self,out:&mut Vec<u8>)->io::Result<Option<u32>> {
            let mut buffer=[0u8;8192];let mut n=0;let mut exit=0;
            let result=unsafe {nw_process_poll(self.0,buffer.as_mut_ptr(),buffer.len() as u32,&mut n,&mut exit)};
            if result<0 {return Err(io::Error::other("worker output failure"));}
            out.extend_from_slice(&buffer[..n as usize]);if result==0 {Ok(Some(exit))}else{Ok(None)}
        }
        pub fn terminate(&mut self)->io::Result<()> {
            if unsafe {nw_process_terminate(self.0)}==0 {Ok(())} else {Err(io::Error::other("worker exit not verified"))}
        }
    }
    impl Drop for Process { fn drop(&mut self) {unsafe {nw_process_free(self.0)}} }
}
#[cfg(not(windows))] mod platform {
    use super::*;
    pub struct Process;
    impl Process {
        pub fn start(_: &Path,_:&[u8])->io::Result<Self>{Err(io::Error::new(io::ErrorKind::Unsupported,"Windows SAPI is unavailable on this platform"))}
        pub fn poll(&mut self,_:&mut Vec<u8>)->io::Result<Option<u32>>{Err(io::Error::new(io::ErrorKind::Unsupported,"Windows only"))}
        pub fn terminate(&mut self)->io::Result<()>{Ok(())}
    }
}
pub use platform::Process;
