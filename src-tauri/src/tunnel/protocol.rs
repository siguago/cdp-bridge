use serde::{Deserialize, Serialize};

use crate::cdp::ChromeTarget;

/// Page information (compatible with backend Page model)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: String,
    #[serde(rename = "type")]
    pub page_type: String,
    pub title: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web_socket_debugger_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub browser_id: Option<String>,
}

impl From<ChromeTarget> for Page {
    fn from(target: ChromeTarget) -> Self {
        Page {
            id: target.id,
            page_type: target.target_type,
            title: target.title,
            url: target.url,
            web_socket_debugger_url: target.web_socket_debugger_url,
            browser_id: None,
        }
    }
}

/// Browser information (Chrome instance managed by Bridge)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Browser {
    pub browser_id: String,
    pub port: u16,
    pub name: String,
    pub status: String,  // "online", "offline"
    pub pages: Vec<Page>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web_socket_debugger_url: Option<String>,
}

/// Browser event types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserEventType {
    Started,
    Stopped,
    Crashed,
    PageOpened,
    PageClosed,
}

/// Session information for tracking active CDP sessions
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub id: String,
    pub page_id: String,
    pub page_title: String,
    pub page_url: String,
    pub attached_at: u64,
}

/// Tunnel message types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TunnelMessage {
    /// Authentication request (bridge -> server)
    Auth {
        key: String,
        #[serde(rename = "bridgeName")]
        bridge_name: String,
        version: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        timestamp: Option<u64>,
    },

    /// Authentication result (server -> bridge)
    AuthResult {
        success: bool,
        #[serde(rename = "bridgeId", skip_serializing_if = "Option::is_none")]
        bridge_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },

    /// Heartbeat (bidirectional)
    Heartbeat {
        timestamp: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        browsers: Option<Vec<Browser>>,
    },

    /// Heartbeat acknowledgment (bidirectional)
    HeartbeatAck { timestamp: u64 },

    /// Request to list pages (server -> bridge)
    ListPages {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        #[serde(rename = "browserId", skip_serializing_if = "Option::is_none")]
        browser_id: Option<String>,
    },

    /// Page list response (bridge -> server)
    PageList {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        pages: Vec<Page>,
    },

    /// Request to attach to a page (server -> bridge)
    AttachPage {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        #[serde(rename = "pageId")]
        page_id: String,
    },

    /// Attach result (bridge -> server)
    AttachResult {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        success: bool,
        #[serde(rename = "sessionId", skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
        #[serde(rename = "pageId", skip_serializing_if = "Option::is_none")]
        page_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },

    /// Detach from a page (server -> bridge)
    DetachPage {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        #[serde(rename = "sessionId")]
        session_id: String,
    },

    /// Detach result (bridge -> server)
    DetachResult {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        success: bool,
        #[serde(rename = "sessionId")]
        session_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },

    /// CDP message passthrough (bidirectional)
    Cdp {
        #[serde(rename = "sessionId")]
        session_id: String,
        direction: CdpDirection,
        payload: serde_json::Value,
    },

    /// Error message (bidirectional)
    Error {
        code: String,
        message: String,
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        #[serde(rename = "sessionId", skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
    },

    // =========================================================================
    // 新增：浏览器注册和生命周期管理
    // =========================================================================

    /// Register/update browser list (bridge -> server)
    RegisterBrowsers {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        browsers: Vec<Browser>,
    },

    /// Browser lifecycle event (bridge -> server)
    BrowserEvent {
        event: BrowserEventType,
        #[serde(rename = "browserId", skip_serializing_if = "Option::is_none")]
        browser_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        browsers: Option<Vec<Browser>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pages: Option<Vec<Page>>,
        #[serde(rename = "pageId", skip_serializing_if = "Option::is_none")]
        page_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        timestamp: Option<u64>,
    },

    /// Request browser list (server -> bridge)
    ListBrowsers {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
    },

    // =========================================================================
    // 浏览器级别操作 (用于创建/关闭标签页)
    // =========================================================================

    /// Request to create a new target/page (server -> bridge)
    CreateTarget {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        url: String,
        #[serde(rename = "browserId", skip_serializing_if = "Option::is_none")]
        browser_id: Option<String>,
    },

    /// Create target result (bridge -> server)
    CreateTargetResult {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        success: bool,
        #[serde(rename = "targetId", skip_serializing_if = "Option::is_none")]
        target_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },

    /// Request to close a target/page (server -> bridge)
    CloseTarget {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        #[serde(rename = "targetId")]
        target_id: String,
        #[serde(rename = "browserId", skip_serializing_if = "Option::is_none")]
        browser_id: Option<String>,
    },

    /// Close target result (bridge -> server)
    CloseTargetResult {
        #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        success: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

/// CDP message direction
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CdpDirection {
    Request,
    Response,
    Event,
}

impl TunnelMessage {
    pub fn auth(key: &str, bridge_name: &str) -> Self {
        Self::Auth {
            key: key.to_string(),
            bridge_name: bridge_name.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            timestamp: Some(current_timestamp()),
        }
    }

    pub fn heartbeat() -> Self {
        Self::Heartbeat {
            timestamp: current_timestamp(),
            browsers: None,
        }
    }

    pub fn heartbeat_with_browsers(browsers: Vec<Browser>) -> Self {
        Self::Heartbeat {
            timestamp: current_timestamp(),
            browsers: Some(browsers),
        }
    }

    pub fn heartbeat_ack(timestamp: u64) -> Self {
        Self::HeartbeatAck { timestamp }
    }

    pub fn page_list(request_id: Option<String>, pages: Vec<Page>) -> Self {
        Self::PageList { request_id, pages }
    }

    pub fn register_browsers(browsers: Vec<Browser>) -> Self {
        Self::RegisterBrowsers { request_id: None, browsers }
    }

    pub fn register_browsers_with_request_id(request_id: Option<String>, browsers: Vec<Browser>) -> Self {
        Self::RegisterBrowsers { request_id, browsers }
    }

    pub fn browser_event_started(browser: Browser) -> Self {
        Self::BrowserEvent {
            event: BrowserEventType::Started,
            browser_id: Some(browser.browser_id.clone()),
            browsers: Some(vec![browser]),
            pages: None,
            page_id: None,
            timestamp: Some(current_timestamp()),
        }
    }

    pub fn browser_event_stopped(browser_id: &str) -> Self {
        Self::BrowserEvent {
            event: BrowserEventType::Stopped,
            browser_id: Some(browser_id.to_string()),
            browsers: None,
            pages: None,
            page_id: None,
            timestamp: Some(current_timestamp()),
        }
    }

    pub fn browser_event_page_opened(browser_id: &str, pages: Vec<Page>) -> Self {
        Self::BrowserEvent {
            event: BrowserEventType::PageOpened,
            browser_id: Some(browser_id.to_string()),
            browsers: None,
            pages: Some(pages),
            page_id: None,
            timestamp: Some(current_timestamp()),
        }
    }

    pub fn browser_event_page_closed(browser_id: &str, page_id: &str) -> Self {
        Self::BrowserEvent {
            event: BrowserEventType::PageClosed,
            browser_id: Some(browser_id.to_string()),
            browsers: None,
            pages: None,
            page_id: Some(page_id.to_string()),
            timestamp: Some(current_timestamp()),
        }
    }

    pub fn attach_result(
        request_id: Option<String>,
        success: bool,
        session_id: Option<String>,
        page_id: Option<String>,
        error: Option<String>,
    ) -> Self {
        Self::AttachResult {
            request_id,
            success,
            session_id,
            page_id,
            error,
        }
    }

    pub fn detach_result(
        request_id: Option<String>,
        success: bool,
        session_id: String,
        error: Option<String>,
    ) -> Self {
        Self::DetachResult {
            request_id,
            success,
            session_id,
            error,
        }
    }

    pub fn cdp_response(session_id: &str, payload: serde_json::Value) -> Self {
        Self::Cdp {
            session_id: session_id.to_string(),
            direction: CdpDirection::Response,
            payload,
        }
    }

    pub fn cdp_event(session_id: &str, payload: serde_json::Value) -> Self {
        Self::Cdp {
            session_id: session_id.to_string(),
            direction: CdpDirection::Event,
            payload,
        }
    }

    pub fn error(code: &str, message: &str) -> Self {
        Self::Error {
            code: code.to_string(),
            message: message.to_string(),
            request_id: None,
            session_id: None,
        }
    }

    pub fn error_with_request_id(code: &str, message: &str, request_id: Option<String>) -> Self {
        Self::Error {
            code: code.to_string(),
            message: message.to_string(),
            request_id,
            session_id: None,
        }
    }

    pub fn error_with_session_id(code: &str, message: &str, session_id: Option<String>) -> Self {
        Self::Error {
            code: code.to_string(),
            message: message.to_string(),
            request_id: None,
            session_id,
        }
    }

    pub fn create_target_result(
        request_id: Option<String>,
        success: bool,
        target_id: Option<String>,
        error: Option<String>,
    ) -> Self {
        Self::CreateTargetResult {
            request_id,
            success,
            target_id,
            error,
        }
    }

    pub fn close_target_result(
        request_id: Option<String>,
        success: bool,
        error: Option<String>,
    ) -> Self {
        Self::CloseTargetResult {
            request_id,
            success,
            error,
        }
    }
}

fn current_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
