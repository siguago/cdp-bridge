//! Simple binary+JSON wire protocol for CDP tunneling.
//!
//! Wire format (inside a WebSocket binary message):
//! ```text
//! ┌──────────────┬─────────────────┐
//! │ 1 byte type  │ payload         │
//! └──────────────┴─────────────────┘
//! ```
//!
//! Data messages (MSG_DATA, hot path) use binary encoding:
//! ```text
//! ┌──────┬────────────────┬───────────┬────────────┐
//! │ 0x08 │ 1 byte id_len  │ conn_id   │ raw bytes  │
//! └──────┴────────────────┴───────────┴────────────┘
//! ```
//!
//! All other messages use JSON payloads.

#![allow(dead_code)] // Protocol constants/types are defined for completeness; not all are used yet.

use serde::{Deserialize, Serialize};

// --- Message type constants ---

pub const MSG_AUTH: u8 = 0x01;
pub const MSG_AUTH_RESULT: u8 = 0x02;
pub const MSG_REGISTER_CHROME: u8 = 0x03;
pub const MSG_CHROME_REGISTERED: u8 = 0x04;
pub const MSG_UNREGISTER_CHROME: u8 = 0x05;
pub const MSG_CONNECT: u8 = 0x06;
pub const MSG_CONNECT_ACK: u8 = 0x07;
pub const MSG_DATA: u8 = 0x08;
pub const MSG_CLOSE: u8 = 0x09;
pub const MSG_HEARTBEAT: u8 = 0x0A;
pub const MSG_HEARTBEAT_ACK: u8 = 0x0B;
pub const MSG_ERROR: u8 = 0x0C;
pub const MSG_STATE_SYNC: u8 = 0x0D;
pub const MSG_STATE_SYNC_ACK: u8 = 0x0E;
pub const MSG_HEALTH_CHECK: u8 = 0x0F;
pub const MSG_HEALTH_CHECK_RESULT: u8 = 0x10;

// --- Message structs (JSON-serialized, camelCase) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Auth {
    pub key: String,
    pub bridge_name: String,
    pub version: String,
    pub timestamp: u64,
    pub nonce: String,
    pub machine_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthResult {
    pub success: bool,
    pub bridge_id: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterChrome {
    pub chrome_id: String,
    pub host: String,
    pub port: u32,
    pub user_data_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeRegistered {
    pub chrome_id: String,
    pub local_port: u32,
    pub success: bool,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnregisterChrome {
    pub chrome_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connect {
    pub connection_id: String,
    pub chrome_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectAck {
    pub connection_id: String,
    pub success: bool,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Close {
    pub connection_id: String,
    pub reason: String,
}

pub const CLOSE_REASON_NORMAL: &str = "normal";
pub const CLOSE_REASON_ERROR: &str = "error";
pub const CLOSE_REASON_TIMEOUT: &str = "timeout";
pub const CLOSE_REASON_BRIDGE_DISCONNECT: &str = "bridge_disconnect";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeStatus {
    pub chrome_id: String,
    pub online: bool,
    pub active_connections: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Heartbeat {
    pub timestamp: u64,
    pub chrome_status: Vec<ChromeStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeartbeatAck {
    pub timestamp: u64,
    pub server_time: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Error {
    pub code: u32,
    pub message: String,
    pub connection_id: String,
    pub chrome_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeStateInfo {
    pub chrome_id: String,
    pub host: String,
    pub port: u32,
    pub online: bool,
    pub active_connections: u32,
    pub registered_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateSync {
    pub version: u64,
    pub chrome_states: Vec<ChromeStateInfo>,
    pub is_full_sync: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateSyncAck {
    pub success: bool,
    pub server_version: u64,
    pub missing_chrome_ids: Vec<String>,
    pub stale_chrome_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheck {
    pub chrome_id: String,
    pub check_connectivity: bool,
    pub timeout_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheckResult {
    pub chrome_id: String,
    pub healthy: bool,
    pub latency_ms: u32,
    pub error: String,
}

// --- Encode/Decode ---

/// Encode a JSON message with a type prefix byte.
/// For Data messages, use `encode_data` instead.
pub fn encode<T: Serialize>(msg_type: u8, payload: &T) -> Vec<u8> {
    let json = serde_json::to_vec(payload).expect("JSON serialization should not fail");
    let mut buf = Vec::with_capacity(1 + json.len());
    buf.push(msg_type);
    buf.extend_from_slice(&json);
    buf
}

/// Encode a Data message with binary encoding (hot path, no JSON).
pub fn encode_data(conn_id: &str, data: &[u8]) -> Vec<u8> {
    let id_len = conn_id.len();
    let mut buf = Vec::with_capacity(1 + 1 + id_len + data.len());
    buf.push(MSG_DATA);
    buf.push(id_len as u8);
    buf.extend_from_slice(conn_id.as_bytes());
    buf.extend_from_slice(data);
    buf
}

/// Decode: split a wire message into (type, payload).
/// For MSG_DATA, call `decode_data` on the payload.
/// For others, use `serde_json::from_slice` on the payload.
pub fn decode(data: &[u8]) -> Option<(u8, &[u8])> {
    if data.is_empty() {
        return None;
    }
    Some((data[0], &data[1..]))
}

/// Decode a Data message payload (binary).
/// Returns (connection_id, raw_data).
pub fn decode_data(payload: &[u8]) -> Option<(&str, &[u8])> {
    if payload.is_empty() {
        return None;
    }
    let id_len = payload[0] as usize;
    if payload.len() < 1 + id_len {
        return None;
    }
    let conn_id = std::str::from_utf8(&payload[1..1 + id_len]).ok()?;
    let raw = &payload[1 + id_len..];
    Some((conn_id, raw))
}
