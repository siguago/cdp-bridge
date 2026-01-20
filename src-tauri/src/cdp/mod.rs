mod client;
mod protocol;

pub use client::CDPClient;
pub use protocol::{CDPEvent, CDPMessage, CDPRequest, CDPResponse, ChromeTarget};
