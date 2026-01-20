use serde::{Deserialize, Serialize};

/// CDP Request message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CDPRequest {
    pub id: u64,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "sessionId")]
    pub session_id: Option<String>,
}

/// CDP Response message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CDPResponse {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CDPError>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "sessionId")]
    pub session_id: Option<String>,
}

/// CDP Event message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CDPEvent {
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "sessionId")]
    pub session_id: Option<String>,
}

/// CDP Error
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CDPError {
    pub code: i64,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

/// Chrome target (tab/page) information
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeTarget {
    pub id: String,
    #[serde(rename = "type")]
    pub target_type: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub web_socket_debugger_url: Option<String>,
    #[serde(default)]
    pub dev_tools_frontend_url: Option<String>,
    #[serde(default)]
    pub favicon_url: Option<String>,
}

/// CDP message type for parsing incoming messages
#[derive(Debug, Clone)]
pub enum CDPMessage {
    Response(CDPResponse),
    Event(CDPEvent),
}

impl CDPMessage {
    pub fn parse(text: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;

        if value.get("id").is_some() {
            // It's a response
            serde_json::from_value(value).ok().map(CDPMessage::Response)
        } else if value.get("method").is_some() {
            // It's an event
            serde_json::from_value(value).ok().map(CDPMessage::Event)
        } else {
            None
        }
    }
}
