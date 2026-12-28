use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PrismError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("Server returned unexpected status {status} for {url}")]
    UnexpectedStatus { status: u16, url: String },

    #[error("{0}")]
    Blocked(String),

    #[error("SHA-256 mismatch for {path}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        path: PathBuf,
        expected: String,
        actual: String,
    },

    #[error("Invalid download configuration: {0}")]
    InvalidConfig(String),

    #[error("Unsupported format or missing helper tool: {0}")]
    Unsupported(String),

    #[error("Conversion failed: {0}")]
    Conversion(String),

    #[error("Helper tool '{tool}' is required: {reason}")]
    HelperRequired { tool: String, reason: String },
}

pub type Result<T> = std::result::Result<T, PrismError>;
