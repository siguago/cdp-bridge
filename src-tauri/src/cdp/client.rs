use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::error::{AppError, Result};

use super::protocol::{CDPMessage, CDPRequest, CDPResponse, ChromeTarget};

/// Callback for CDP messages (used for tunneling)
/// Called when responses or events need to be forwarded
#[allow(dead_code)] // May be used for future CDP tunneling features
pub type CDPMessageCallback = Arc<dyn Fn(CDPMessage) + Send + Sync>;

#[allow(dead_code)] // CDPClient methods except get_targets are for future use
pub struct CDPClient {
    sender: mpsc::Sender<String>,
    next_id: AtomicU64,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<CDPResponse>>>>,
}

#[allow(dead_code)] // CDPClient methods except get_targets are for future use
impl CDPClient {
    /// Connect to Chrome CDP via WebSocket
    pub async fn connect(port: u16) -> Result<Self> {
        // Get the browser WebSocket URL
        let version_url = format!("http://127.0.0.1:{}/json/version", port);
        let version: serde_json::Value = reqwest::get(&version_url)
            .await
            .map_err(|e| AppError::CDPConnectionFailed(e.to_string()))?
            .json()
            .await
            .map_err(|e| AppError::CDPConnectionFailed(e.to_string()))?;

        let ws_url = version["webSocketDebuggerUrl"]
            .as_str()
            .ok_or_else(|| AppError::CDPConnectionFailed("No WebSocket URL found".to_string()))?;

        Self::connect_to_ws_url(ws_url, None).await
    }

    /// Connect to a specific target
    pub async fn connect_to_target(port: u16, target_id: &str) -> Result<Self> {
        Self::connect_to_target_with_callback(port, target_id, None).await
    }

    /// Connect to a specific target with callback support (for tunneling)
    ///
    /// The callback is invoked for:
    /// - CDP responses that are NOT in the local pending map (tunneled requests)
    /// - All CDP events
    pub async fn connect_to_target_with_callback(
        port: u16,
        target_id: &str,
        callback: Option<CDPMessageCallback>,
    ) -> Result<Self> {
        let targets = Self::get_targets(port).await?;
        let target = targets
            .iter()
            .find(|t| t.id == target_id)
            .ok_or_else(|| AppError::CDPConnectionFailed("Target not found".to_string()))?;

        let ws_url = target
            .web_socket_debugger_url
            .as_ref()
            .ok_or_else(|| AppError::CDPConnectionFailed("Target has no WebSocket URL".to_string()))?;

        tracing::info!("Connecting to target: {} ({})", target.title, ws_url);

        Self::connect_to_ws_url(ws_url, callback).await
    }

    /// Internal method to connect to a WebSocket URL
    async fn connect_to_ws_url(ws_url: &str, callback: Option<CDPMessageCallback>) -> Result<Self> {
        tracing::info!("Connecting to CDP WebSocket: {}", ws_url);

        let (ws_stream, _) = connect_async(ws_url)
            .await
            .map_err(|e| AppError::CDPConnectionFailed(e.to_string()))?;

        let (mut write, mut read) = ws_stream.split();

        let (tx, mut rx) = mpsc::channel::<String>(100);
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<CDPResponse>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let pending_clone = pending.clone();

        // Send task
        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if write.send(Message::Text(msg.into())).await.is_err() {
                    break;
                }
            }
        });

        // Receive task - handles responses and events
        tokio::spawn(async move {
            while let Some(Ok(msg)) = read.next().await {
                if let Message::Text(text) = msg {
                    if let Some(cdp_msg) = CDPMessage::parse(&text) {
                        match &cdp_msg {
                            CDPMessage::Response(resp) => {
                                // First try to find in local pending map
                                let mut pending = pending_clone.lock();
                                if let Some(sender) = pending.remove(&resp.id) {
                                    let _ = sender.send(resp.clone());
                                } else {
                                    // Not a local request - this is a tunneled response
                                    // Forward via callback
                                    drop(pending); // Release lock before callback
                                    if let Some(ref cb) = callback {
                                        cb(cdp_msg);
                                    }
                                }
                            }
                            CDPMessage::Event(event) => {
                                // Events are always forwarded via callback
                                tracing::debug!("CDP Event: {}", event.method);
                                if let Some(ref cb) = callback {
                                    cb(cdp_msg);
                                }
                            }
                        }
                    }
                }
            }
        });

        Ok(Self {
            sender: tx,
            next_id: AtomicU64::new(1),
            pending,
        })
    }

    /// Get all Chrome targets (tabs)
    pub async fn get_targets(port: u16) -> Result<Vec<ChromeTarget>> {
        let url = format!("http://127.0.0.1:{}/json/list", port);
        let targets: Vec<ChromeTarget> = reqwest::get(&url)
            .await
            .map_err(|e| AppError::CDPConnectionFailed(e.to_string()))?
            .json()
            .await
            .map_err(|e| AppError::CDPConnectionFailed(e.to_string()))?;

        // Filter to only page targets
        let page_targets: Vec<ChromeTarget> = targets
            .into_iter()
            .filter(|t| t.target_type == "page")
            .collect();

        Ok(page_targets)
    }

    /// Send a CDP command and wait for response
    pub async fn send_command(
        &self,
        method: &str,
        params: Option<serde_json::Value>,
    ) -> Result<serde_json::Value> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);

        let request = CDPRequest {
            id,
            method: method.to_string(),
            params,
            session_id: None,
        };

        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(id, tx);

        let msg = serde_json::to_string(&request)?;
        self.sender
            .send(msg)
            .await
            .map_err(|e| AppError::CDPRequestFailed(e.to_string()))?;

        // Wait for response with timeout
        let response = tokio::time::timeout(std::time::Duration::from_secs(30), rx)
            .await
            .map_err(|_| AppError::CDPRequestFailed("Request timeout".to_string()))?
            .map_err(|_| AppError::CDPRequestFailed("Channel closed".to_string()))?;

        if let Some(error) = response.error {
            return Err(AppError::CDPRequestFailed(error.message));
        }

        Ok(response.result.unwrap_or(serde_json::Value::Null))
    }

    /// Send a raw CDP request (used for tunneling)
    pub async fn send_raw(&self, request: CDPRequest) -> Result<()> {
        let msg = serde_json::to_string(&request)?;
        self.sender
            .send(msg)
            .await
            .map_err(|e| AppError::CDPRequestFailed(e.to_string()))?;
        Ok(())
    }
}
