use crate::model::ErrorInfo;
use std::fmt::{Display, Formatter};

pub type Result<T> = std::result::Result<T, ErrorInfo>;
impl Display for ErrorInfo {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result { write!(f, "{}: {}", self.code, self.message) }
}
impl std::error::Error for ErrorInfo {}
pub fn error(code: &str, message: &str) -> ErrorInfo { ErrorInfo { code: code.into(), message: message.into() } }
pub fn require(ok: bool, code: &str, message: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(error(code, message)) }
}
impl From<std::io::Error> for ErrorInfo {
    fn from(e: std::io::Error) -> Self {
        // Stable public diagnostics. Do not leak source text or private filesystem paths.
        let code = match e.kind() {
            std::io::ErrorKind::NotFound => "FILE_MISSING",
            std::io::ErrorKind::AlreadyExists => "DESTINATION_EXISTS",
            std::io::ErrorKind::PermissionDenied => "ACCESS_DENIED",
            _ => "IO_ERROR",
        };
        error(code, "The filesystem operation failed; originals were not intentionally removed.")
    }
}
impl From<serde_json::Error> for ErrorInfo {
    fn from(_: serde_json::Error) -> Self { error("INVALID_JSON", "The JSON is malformed or does not match the supported contract.") }
}
impl From<rusqlite::Error> for ErrorInfo {
    fn from(_: rusqlite::Error) -> Self { error("DATABASE_ERROR", "The project database operation failed. Preserve this workspace for recovery.") }
}
impl From<hound::Error> for ErrorInfo {
    fn from(_: hound::Error) -> Self { error("INVALID_WAV", "The audio is not a supported, complete RIFF PCM WAV file.") }
}
impl ErrorInfo {
    pub fn exit_code(&self) -> i32 {
        match self.code.as_str() {
            "CANCELLED" => 130,
            "PROJECT_BUSY" | "BACKEND_UNAVAILABLE" | "VOICE_UNAVAILABLE" | "TOOL_MISSING" => 3,
            "REVISION_CONFLICT" | "STALE_PLAN" | "STALE_TAKE" | "REQUEST_CONFLICT" => 4,
            "INVALID_JSON" | "INVALID_INPUT" | "UNSUPPORTED" | "INVALID_WAV" | "PATH_REJECTED" | "LIMIT_EXCEEDED" | "UNKNOWN_VERSION" => 2,
            _ => 1,
        }
    }
}
