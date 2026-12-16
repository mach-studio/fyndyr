use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum ServiceError {
    Io(std::io::Error),
    Ssh(ssh2::Error),
    InvalidPath(PathBuf),
    Other(String),
}

impl From<String> for ServiceError {
    fn from(value: String) -> Self {
        tracing::error!("Caught a Service Error: {:?}", value);
        ServiceError::Other(value)
    }
}

impl From<std::io::Error> for ServiceError {
    fn from(value: std::io::Error) -> Self {
        tracing::error!("Caught a Service I/O Error: {:?}", value);
        ServiceError::Io(value)
    }
}

impl From<ssh2::Error> for ServiceError {
    fn from(value: ssh2::Error) -> Self {
        tracing::error!("Caught a Service ssh2 Error: {:?}", value);
        ServiceError::Ssh(value)
    }
}

impl From<PathBuf> for ServiceError {
    fn from(value: PathBuf) -> Self {
        tracing::error!("Caught a Service ssh2 Error: {:?}", value);
        ServiceError::InvalidPath(value)
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServiceError::Io(e) => write!(f, "I/O Error: {:#?}", e),
            ServiceError::Ssh(e) => write!(f, "SSH Error: {:#?}", e),
            ServiceError::Other(e) => write!(f, "Other Error: {:#?}", e),
            ServiceError::InvalidPath(e) => write!(f, "Invalid Path: {:#?}", e),
        }
    }
}
