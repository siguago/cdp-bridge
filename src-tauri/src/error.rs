use thiserror::Error;

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Chrome not found on this system")]
    ChromeNotFound,

    #[error("Chrome failed to start: {0}")]
    ChromeStartFailed(String),

    #[allow(dead_code)] // Available for future use
    #[error("Chrome is not running")]
    ChromeNotRunning,

    #[error("Chrome startup timeout")]
    ChromeStartupTimeout,

    #[error("Port {0} is already in use by another application")]
    PortInUse(u16),

    #[error("CDP connection failed: {0}")]
    CDPConnectionFailed(String),

    #[error("CDP request failed: {0}")]
    CDPRequestFailed(String),

    #[error("Tunnel connection failed: {0}")]
    TunnelConnectionFailed(String),

    #[error("Tunnel authentication failed: {0}")]
    TunnelAuthFailed(String),

    #[allow(dead_code)] // Available for future use
    #[error("Tunnel not connected")]
    TunnelNotConnected,

    #[error("Config error: {0}")]
    ConfigError(String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("Request error: {0}")]
    RequestError(#[from] reqwest::Error),
}

// Implement serialization for Tauri
impl serde::Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
