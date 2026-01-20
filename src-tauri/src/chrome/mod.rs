mod manager;
mod detector;

pub use manager::{ChromeManager, ChromeStatus, InstanceStatus};
pub use detector::detect_chrome;
