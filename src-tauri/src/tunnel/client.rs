use futures_util::{SinkExt, StreamExt};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::cdp::{CDPClient, CDPMessage};
use crate::chrome::ChromeManager;
use crate::config::AppConfig;
use crate::error::{AppError, Result};

use super::protocol::{Browser, BrowserEventType, CdpDirection, Page, SessionInfo, TunnelMessage};

/// Tunnel connection state
#[derive(Debug, Clone, Default)]
pub struct TunnelState {
    pub connected: bool,
    pub reconnecting: bool,
    pub reconnect_attempts: u32,
    pub next_retry_ms: u64,
    pub bridge_id: Option<String>,
    pub server_url: Option<String>,
    pub last_heartbeat: Option<u64>,
    pub latency_ms: Option<u64>,
}

/// Parameters for reconnection
#[derive(Clone)]
struct ReconnectParams {
    server_url: String,
    auth_key: String,
    bridge_name: String,
    chrome_port: u16,
    app_handle: Option<AppHandle>,
    chrome_manager: Option<Arc<ChromeManager>>,
    config: Option<Arc<RwLock<AppConfig>>>,
    // Shared references from TunnelClient for updating channels
    sender: Arc<RwLock<Option<mpsc::Sender<TunnelMessage>>>>,
    shutdown: Arc<RwLock<Option<mpsc::Sender<()>>>>,
    sessions: Arc<RwLock<HashMap<String, (Arc<CDPClient>, SessionInfo)>>>,
}

pub struct TunnelClient {
    state: Arc<RwLock<TunnelState>>,
    sender: Arc<RwLock<Option<mpsc::Sender<TunnelMessage>>>>,
    sessions: Arc<RwLock<HashMap<String, (Arc<CDPClient>, SessionInfo)>>>,
    shutdown: Arc<RwLock<Option<mpsc::Sender<()>>>>,
    /// Flag to indicate manual disconnect (should not trigger reconnect)
    manually_disconnected: Arc<RwLock<bool>>,
    /// Sender to stop the reconnect loop
    reconnect_cancel: Arc<RwLock<Option<mpsc::Sender<()>>>>,
}

impl TunnelClient {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(TunnelState::default())),
            sender: Arc::new(RwLock::new(None)),
            sessions: Arc::new(RwLock::new(HashMap::new())),
            shutdown: Arc::new(RwLock::new(None)),
            manually_disconnected: Arc::new(RwLock::new(false)),
            reconnect_cancel: Arc::new(RwLock::new(None)),
        }
    }

    /// Connect to the tunnel server
    pub async fn connect(
        &self,
        server_url: &str,
        auth_key: &str,
        bridge_name: &str,
        chrome_port: u16,
        app_handle: Option<AppHandle>,
        chrome_manager: Option<Arc<ChromeManager>>,
        config: Option<Arc<RwLock<AppConfig>>>,
    ) -> Result<()> {
        // Reset manually_disconnected flag for new connection
        *self.manually_disconnected.write() = false;

        // Cancel any existing reconnect loop
        let reconnect_cancel = self.reconnect_cancel.write().take();
        if let Some(tx) = reconnect_cancel {
            let _ = tx.send(()).await;
        }

        // Store reconnect params for later use
        let reconnect_params = ReconnectParams {
            server_url: server_url.to_string(),
            auth_key: auth_key.to_string(),
            bridge_name: bridge_name.to_string(),
            chrome_port,
            app_handle: app_handle.clone(),
            chrome_manager: chrome_manager.clone(),
            config: config.clone(),
            sender: self.sender.clone(),
            shutdown: self.shutdown.clone(),
            sessions: self.sessions.clone(),
        };

        // Perform the actual connection
        self.connect_internal(reconnect_params).await
    }

    /// Internal connection method (used by both initial connect and reconnect)
    async fn connect_internal(&self, params: ReconnectParams) -> Result<()> {
        // Disconnect existing connection first (but don't set manually_disconnected)
        let shutdown_tx = self.shutdown.write().take();
        if let Some(tx) = shutdown_tx {
            let _ = tx.send(()).await;
        }
        *self.sender.write() = None;
        self.sessions.write().clear();

        tracing::info!("Connecting to tunnel server: {}", params.server_url);

        let (ws_stream, _) = connect_async(&params.server_url)
            .await
            .map_err(|e| AppError::TunnelConnectionFailed(e.to_string()))?;

        let (mut write, mut read) = ws_stream.split();

        // Send authentication
        let auth_msg = TunnelMessage::auth(&params.auth_key, &params.bridge_name);
        let auth_json = serde_json::to_string(&auth_msg)?;
        write
            .send(Message::Text(auth_json))
            .await
            .map_err(|e| AppError::TunnelConnectionFailed(e.to_string()))?;

        // Wait for auth response
        let auth_response = tokio::time::timeout(Duration::from_secs(10), read.next())
            .await
            .map_err(|_| AppError::TunnelAuthFailed("Authentication timeout".to_string()))?
            .ok_or_else(|| AppError::TunnelAuthFailed("Connection closed".to_string()))?
            .map_err(|e| AppError::TunnelAuthFailed(e.to_string()))?;

        let auth_result = match auth_response {
            Message::Text(text) => {
                serde_json::from_str::<TunnelMessage>(&text)?
            }
            _ => return Err(AppError::TunnelAuthFailed("Invalid response".to_string())),
        };

        match auth_result {
            TunnelMessage::AuthResult { success: true, bridge_id, .. } => {
                let mut state = self.state.write();
                state.connected = true;
                state.reconnecting = false;
                state.reconnect_attempts = 0;
                state.next_retry_ms = 0;
                state.bridge_id = bridge_id.clone();
                state.server_url = Some(params.server_url.clone());
                tracing::info!("Authenticated successfully, bridge_id: {:?}", bridge_id);
            }
            TunnelMessage::AuthResult { success: false, error, .. } => {
                return Err(AppError::TunnelAuthFailed(
                    error.unwrap_or_else(|| "Unknown error".to_string()),
                ));
            }
            _ => {
                return Err(AppError::TunnelAuthFailed("Unexpected response".to_string()));
            }
        }

        // Create message channels
        let (tx, mut rx) = mpsc::channel::<TunnelMessage>(100);
        let (shutdown_tx, mut shutdown_rx) = mpsc::channel::<()>(1);

        *self.sender.write() = Some(tx.clone());
        *self.shutdown.write() = Some(shutdown_tx);

        let state = self.state.clone();
        let sessions = self.sessions.clone();
        let manually_disconnected = self.manually_disconnected.clone();
        let reconnect_cancel = self.reconnect_cancel.clone();
        let chrome_port = params.chrome_port;
        let app_handle_clone = params.app_handle.clone();

        // Clone for spawned task
        let chrome_manager_clone = params.chrome_manager.clone();
        let config_clone = params.config.clone();

        // Clone params for reconnection
        let reconnect_params = params.clone();

        // 认证成功后立即发送浏览器列表
        if let Some(browsers) = Self::collect_browsers(&params.chrome_manager, &params.config).await {
            let register_msg = TunnelMessage::register_browsers(browsers);
            let json = serde_json::to_string(&register_msg).unwrap();
            write.send(Message::Text(json)).await
                .map_err(|e| AppError::TunnelConnectionFailed(e.to_string()))?;
            tracing::info!("Sent initial browser registration");
        }

        // Emit connected event if reconnecting
        if let Some(ref handle) = params.app_handle {
            let _ = handle.emit("tunnel-reconnected", serde_json::json!({}));
        }

        // Spawn message handling task
        tokio::spawn(async move {
            let mut heartbeat_interval = tokio::time::interval(Duration::from_secs(30));
            let mut disconnect_reason: Option<String> = None;

            loop {
                tokio::select! {
                    // Shutdown signal
                    _ = shutdown_rx.recv() => {
                        tracing::info!("Tunnel shutdown signal received");
                        break;
                    }

                    // Heartbeat
                    _ = heartbeat_interval.tick() => {
                        let msg = TunnelMessage::heartbeat();
                        let json = serde_json::to_string(&msg).unwrap();
                        if write.send(Message::Text(json)).await.is_err() {
                            disconnect_reason = Some("Failed to send heartbeat".to_string());
                            break;
                        }
                    }

                    // Outgoing messages
                    Some(msg) = rx.recv() => {
                        let json = serde_json::to_string(&msg).unwrap();
                        if write.send(Message::Text(json)).await.is_err() {
                            disconnect_reason = Some("Failed to send message".to_string());
                            break;
                        }
                    }

                    // Incoming messages
                    Some(result) = read.next() => {
                        match result {
                            Ok(Message::Text(text)) => {
                                if let Ok(msg) = serde_json::from_str::<TunnelMessage>(&text) {
                                    Self::handle_message(
                                        msg, &tx, &state, &sessions, chrome_port, &app_handle_clone,
                                        &chrome_manager_clone, &config_clone
                                    ).await;
                                } else {
                                    tracing::warn!("Failed to parse tunnel message: {}", text);
                                }
                            }
                            Ok(Message::Close(_)) => {
                                tracing::info!("Server closed connection");
                                disconnect_reason = Some("Server closed connection".to_string());
                                break;
                            }
                            Err(e) => {
                                tracing::error!("WebSocket error: {}", e);
                                disconnect_reason = Some(e.to_string());
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }

            // Update state on disconnect
            {
                let mut state = state.write();
                state.connected = false;
                state.bridge_id = None;
            }
            tracing::info!("Tunnel disconnected");

            // Check if we should reconnect
            let should_reconnect = !*manually_disconnected.read();
            if should_reconnect {
                // Emit connection lost event
                if let Some(ref handle) = app_handle_clone {
                    let _ = handle.emit("tunnel-connection-lost", serde_json::json!({
                        "error": disconnect_reason.unwrap_or_else(|| "Unknown".to_string())
                    }));
                }

                // Start reconnection loop
                Self::start_reconnect_loop(
                    state,
                    manually_disconnected,
                    reconnect_cancel,
                    reconnect_params,
                ).await;
            }
        });

        Ok(())
    }

    /// Start the reconnection loop with exponential backoff
    async fn start_reconnect_loop(
        state: Arc<RwLock<TunnelState>>,
        manually_disconnected: Arc<RwLock<bool>>,
        reconnect_cancel: Arc<RwLock<Option<mpsc::Sender<()>>>>,
        params: ReconnectParams,
    ) {
        // Create cancel channel for this reconnect loop
        let (cancel_tx, mut cancel_rx) = mpsc::channel::<()>(1);
        *reconnect_cancel.write() = Some(cancel_tx);

        // Update state to reconnecting
        {
            let mut s = state.write();
            s.reconnecting = true;
            s.reconnect_attempts = 0;
        }

        let mut delay_ms: u64 = 1000; // Start with 1 second
        const MAX_DELAY_MS: u64 = 30000; // Max 30 seconds

        loop {
            // Check if manually disconnected
            if *manually_disconnected.read() {
                tracing::info!("Manual disconnect detected, stopping reconnect loop");
                break;
            }

            // Update state
            {
                let mut s = state.write();
                s.reconnect_attempts += 1;
                s.next_retry_ms = delay_ms;
            }

            let attempts = state.read().reconnect_attempts;
            tracing::info!("Reconnection attempt {} in {}ms", attempts, delay_ms);

            // Emit reconnecting event
            if let Some(ref handle) = params.app_handle {
                let _ = handle.emit("tunnel-reconnecting", serde_json::json!({
                    "attempts": attempts,
                    "nextRetryMs": delay_ms
                }));
            }

            // Wait before reconnect (with cancel check)
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                _ = cancel_rx.recv() => {
                    tracing::info!("Reconnect loop cancelled");
                    break;
                }
            }

            // Check again after sleep
            if *manually_disconnected.read() {
                break;
            }

            // Attempt to reconnect
            let result = Self::try_reconnect(&params).await;

            match result {
                Ok((ws_stream, bridge_id)) => {
                    tracing::info!("Reconnected successfully!");

                    // Update state
                    {
                        let mut s = state.write();
                        s.connected = true;
                        s.reconnecting = false;
                        s.reconnect_attempts = 0;
                        s.next_retry_ms = 0;
                        s.bridge_id = bridge_id;
                        s.server_url = Some(params.server_url.clone());
                    }

                    // Start message loop for the new connection
                    Box::pin(Self::run_message_loop(
                        ws_stream,
                        state.clone(),
                        manually_disconnected.clone(),
                        reconnect_cancel.clone(),
                        params.clone(),
                    )).await;

                    // After message loop exits, it will start another reconnect if needed
                    break;
                }
                Err(e) => {
                    tracing::warn!("Reconnection failed: {}", e);
                    // Exponential backoff
                    delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                }
            }
        }

        // Clear reconnecting state if we're exiting
        if *manually_disconnected.read() {
            let mut s = state.write();
            s.reconnecting = false;
            s.reconnect_attempts = 0;
            s.next_retry_ms = 0;
        }
    }

    /// Try to establish a connection (for reconnection)
    async fn try_reconnect(
        params: &ReconnectParams,
    ) -> Result<(
        tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
        Option<String>,
    )> {
        let (ws_stream, _) = connect_async(&params.server_url)
            .await
            .map_err(|e| AppError::TunnelConnectionFailed(e.to_string()))?;

        let (mut write, mut read) = ws_stream.split();

        // Send authentication
        let auth_msg = TunnelMessage::auth(&params.auth_key, &params.bridge_name);
        let auth_json = serde_json::to_string(&auth_msg)?;
        write
            .send(Message::Text(auth_json))
            .await
            .map_err(|e| AppError::TunnelConnectionFailed(e.to_string()))?;

        // Wait for auth response
        let auth_response = tokio::time::timeout(Duration::from_secs(10), read.next())
            .await
            .map_err(|_| AppError::TunnelAuthFailed("Authentication timeout".to_string()))?
            .ok_or_else(|| AppError::TunnelAuthFailed("Connection closed".to_string()))?
            .map_err(|e| AppError::TunnelAuthFailed(e.to_string()))?;

        let auth_result = match auth_response {
            Message::Text(text) => serde_json::from_str::<TunnelMessage>(&text)?,
            _ => return Err(AppError::TunnelAuthFailed("Invalid response".to_string())),
        };

        match auth_result {
            TunnelMessage::AuthResult { success: true, bridge_id, .. } => {
                // Reunite the split stream
                let ws_stream = write.reunite(read).map_err(|_| {
                    AppError::TunnelConnectionFailed("Failed to reunite stream".to_string())
                })?;
                Ok((ws_stream, bridge_id))
            }
            TunnelMessage::AuthResult { success: false, error, .. } => {
                Err(AppError::TunnelAuthFailed(error.unwrap_or_else(|| "Unknown error".to_string())))
            }
            _ => Err(AppError::TunnelAuthFailed("Unexpected response".to_string())),
        }
    }

    /// Run the message loop for an established connection
    async fn run_message_loop(
        ws_stream: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
        state: Arc<RwLock<TunnelState>>,
        manually_disconnected: Arc<RwLock<bool>>,
        reconnect_cancel: Arc<RwLock<Option<mpsc::Sender<()>>>>,
        params: ReconnectParams,
    ) {
        let (mut write, mut read) = ws_stream.split();

        // Create message channels and store them in shared state
        let (tx, mut rx) = mpsc::channel::<TunnelMessage>(100);
        let (shutdown_tx, mut shutdown_rx) = mpsc::channel::<()>(1);

        // Update shared references so disconnect() can work
        *params.sender.write() = Some(tx.clone());
        *params.shutdown.write() = Some(shutdown_tx);
        // Clear old sessions and use the shared sessions map
        params.sessions.write().clear();

        let sessions = params.sessions.clone();
        let chrome_port = params.chrome_port;
        let app_handle_clone = params.app_handle.clone();
        let chrome_manager_clone = params.chrome_manager.clone();
        let config_clone = params.config.clone();

        // Send browser list after reconnection
        if let Some(browsers) = Self::collect_browsers(&params.chrome_manager, &params.config).await {
            let register_msg = TunnelMessage::register_browsers(browsers);
            let json = serde_json::to_string(&register_msg).unwrap();
            let _ = write.send(Message::Text(json)).await;
            tracing::info!("Sent browser registration after reconnection");
        }

        // Emit reconnected event
        if let Some(ref handle) = params.app_handle {
            let _ = handle.emit("tunnel-reconnected", serde_json::json!({}));
        }

        let mut heartbeat_interval = tokio::time::interval(Duration::from_secs(30));
        let mut disconnect_reason: Option<String> = None;

        loop {
            tokio::select! {
                // Shutdown signal
                _ = shutdown_rx.recv() => {
                    tracing::info!("Tunnel shutdown signal received");
                    break;
                }

                // Heartbeat
                _ = heartbeat_interval.tick() => {
                    let msg = TunnelMessage::heartbeat();
                    let json = serde_json::to_string(&msg).unwrap();
                    if write.send(Message::Text(json)).await.is_err() {
                        disconnect_reason = Some("Failed to send heartbeat".to_string());
                        break;
                    }
                }

                // Outgoing messages
                Some(msg) = rx.recv() => {
                    let json = serde_json::to_string(&msg).unwrap();
                    if write.send(Message::Text(json)).await.is_err() {
                        disconnect_reason = Some("Failed to send message".to_string());
                        break;
                    }
                }

                // Incoming messages
                Some(result) = read.next() => {
                    match result {
                        Ok(Message::Text(text)) => {
                            if let Ok(msg) = serde_json::from_str::<TunnelMessage>(&text) {
                                Self::handle_message(
                                    msg, &tx, &state, &sessions, chrome_port, &app_handle_clone,
                                    &chrome_manager_clone, &config_clone
                                ).await;
                            } else {
                                tracing::warn!("Failed to parse tunnel message: {}", text);
                            }
                        }
                        Ok(Message::Close(_)) => {
                            tracing::info!("Server closed connection");
                            disconnect_reason = Some("Server closed connection".to_string());
                            break;
                        }
                        Err(e) => {
                            tracing::error!("WebSocket error: {}", e);
                            disconnect_reason = Some(e.to_string());
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        // Update state on disconnect
        {
            let mut s = state.write();
            s.connected = false;
            s.bridge_id = None;
        }
        tracing::info!("Tunnel disconnected (reconnect loop)");

        // Check if we should reconnect again
        let should_reconnect = !*manually_disconnected.read();
        if should_reconnect {
            // Emit connection lost event
            if let Some(ref handle) = app_handle_clone {
                let _ = handle.emit("tunnel-connection-lost", serde_json::json!({
                    "error": disconnect_reason.unwrap_or_else(|| "Unknown".to_string())
                }));
            }

            // Start another reconnection loop
            Box::pin(Self::start_reconnect_loop(
                state,
                manually_disconnected,
                reconnect_cancel,
                params,
            )).await;
        }
    }

    /// Disconnect from the tunnel server
    pub async fn disconnect(&self) -> Result<()> {
        // Set manual disconnect flag to prevent reconnection
        *self.manually_disconnected.write() = true;

        // Cancel any ongoing reconnection loop
        let reconnect_cancel = self.reconnect_cancel.write().take();
        if let Some(tx) = reconnect_cancel {
            let _ = tx.send(()).await;
        }

        // Take shutdown_tx out of lock before await
        let shutdown_tx = self.shutdown.write().take();
        if let Some(tx) = shutdown_tx {
            let _ = tx.send(()).await;
        }

        *self.sender.write() = None;
        self.sessions.write().clear();

        {
            let mut state = self.state.write();
            state.connected = false;
            state.reconnecting = false;
            state.reconnect_attempts = 0;
            state.next_retry_ms = 0;
            state.bridge_id = None;
        }

        Ok(())
    }

    /// Get current tunnel state
    pub fn get_state(&self) -> TunnelState {
        self.state.read().clone()
    }

    /// Get all active sessions
    pub fn get_sessions(&self) -> Vec<SessionInfo> {
        self.sessions
            .read()
            .values()
            .map(|(_, info)| info.clone())
            .collect()
    }

    /// Collect all running browsers and their pages
    async fn collect_browsers(
        chrome_manager: &Option<Arc<ChromeManager>>,
        config: &Option<Arc<RwLock<AppConfig>>>,
    ) -> Option<Vec<Browser>> {
        let (manager, cfg) = match (chrome_manager, config) {
            (Some(m), Some(c)) => (m, c),
            _ => return None,
        };

        let instances = cfg.read().chrome_instances.clone();
        let mut browsers = Vec::new();

        for instance in instances {
            if manager.is_instance_running(&instance.id) {
                // Get pages for this browser
                let targets = CDPClient::get_targets(instance.port).await.unwrap_or_default();
                let browser_id = format!("chrome-{}", instance.port);
                let pages: Vec<Page> = targets.into_iter().map(|t| {
                    let mut page = Page::from(t);
                    page.browser_id = Some(browser_id.clone());
                    page
                }).collect();

                browsers.push(Browser {
                    browser_id,
                    port: instance.port,
                    name: instance.name.clone(),
                    status: "online".to_string(),
                    pages,
                    web_socket_debugger_url: None,
                });
            }
        }

        if browsers.is_empty() {
            None
        } else {
            Some(browsers)
        }
    }

    /// Handle incoming tunnel message
    async fn handle_message(
        msg: TunnelMessage,
        tx: &mpsc::Sender<TunnelMessage>,
        state: &Arc<RwLock<TunnelState>>,
        sessions: &Arc<RwLock<HashMap<String, (Arc<CDPClient>, SessionInfo)>>>,
        chrome_port: u16,
        app_handle: &Option<AppHandle>,
        chrome_manager: &Option<Arc<ChromeManager>>,
        config: &Option<Arc<RwLock<AppConfig>>>,
    ) {
        match msg {
            TunnelMessage::HeartbeatAck { timestamp } => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64;

                let mut state = state.write();
                state.last_heartbeat = Some(now);
                state.latency_ms = Some(now.saturating_sub(timestamp));
            }

            TunnelMessage::Heartbeat { timestamp, .. } => {
                let _ = tx.send(TunnelMessage::heartbeat_ack(timestamp)).await;
            }

            // 处理 ListBrowsers 请求 - 返回所有运行中的浏览器
            TunnelMessage::ListBrowsers { request_id } => {
                tracing::info!("Received ListBrowsers request, request_id: {:?}", request_id);
                if let Some(browsers) = Self::collect_browsers(chrome_manager, config).await {
                    let _ = tx.send(TunnelMessage::register_browsers_with_request_id(request_id, browsers)).await;
                    tracing::info!("Sent browser list in response to ListBrowsers");
                } else {
                    // 如果没有 chrome_manager/config，回退到单实例模式
                    let targets = CDPClient::get_targets(chrome_port).await.unwrap_or_default();
                    let browser_id = format!("chrome-{}", chrome_port);
                    let pages: Vec<Page> = targets.into_iter().map(|t| {
                        let mut page = Page::from(t);
                        page.browser_id = Some(browser_id.clone());
                        page
                    }).collect();

                    let browser = Browser {
                        browser_id,
                        port: chrome_port,
                        name: format!("Chrome (port {})", chrome_port),
                        status: "online".to_string(),
                        pages,
                        web_socket_debugger_url: None,
                    };
                    let _ = tx.send(TunnelMessage::register_browsers_with_request_id(request_id, vec![browser])).await;
                    tracing::info!("Sent single browser in response to ListBrowsers (fallback mode)");
                }
            }

            TunnelMessage::ListPages { request_id, browser_id: _ } => {
                let targets = CDPClient::get_targets(chrome_port).await.unwrap_or_default();
                let pages: Vec<Page> = targets.into_iter().map(Page::from).collect();
                let _ = tx.send(TunnelMessage::page_list(request_id, pages)).await;
            }

            TunnelMessage::AttachPage { request_id, page_id } => {
                // First get page info for metadata
                let page_info = CDPClient::get_targets(chrome_port)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .find(|t| t.id == page_id);

                // Generate session_id first so we can use it in the callback
                let session_id = uuid::Uuid::new_v4().to_string();
                let session_id_for_callback = session_id.clone();
                let tx_for_callback = tx.clone();

                // Create CDP callback - forwards responses/events back to server
                let callback = Arc::new(move |cdp_msg: CDPMessage| {
                    let session_id = session_id_for_callback.clone();
                    let tx = tx_for_callback.clone();

                    let tunnel_msg = match cdp_msg {
                        CDPMessage::Response(resp) => {
                            let payload = serde_json::to_value(&resp).unwrap_or_default();
                            TunnelMessage::cdp_response(&session_id, payload)
                        }
                        CDPMessage::Event(event) => {
                            let payload = serde_json::to_value(&event).unwrap_or_default();
                            TunnelMessage::cdp_event(&session_id, payload)
                        }
                    };

                    // Spawn async task to send message
                    tokio::spawn(async move {
                        let _ = tx.send(tunnel_msg).await;
                    });
                });

                match CDPClient::connect_to_target_with_callback(chrome_port, &page_id, Some(callback)).await {
                    Ok(client) => {
                        let session_info = SessionInfo {
                            id: session_id.clone(),
                            page_id: page_id.clone(),
                            page_title: page_info.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
                            page_url: page_info.as_ref().map(|t| t.url.clone()).unwrap_or_default(),
                            attached_at: std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap()
                                .as_millis() as u64,
                        };

                        // Emit session attached event
                        if let Some(handle) = app_handle {
                            let _ = handle.emit("tunnel-session-attached", session_info.clone());
                        }

                        sessions.write().insert(session_id.clone(), (Arc::new(client), session_info));
                        let _ = tx
                            .send(TunnelMessage::attach_result(request_id, true, Some(session_id), Some(page_id), None))
                            .await;
                    }
                    Err(e) => {
                        let _ = tx
                            .send(TunnelMessage::attach_result(request_id, false, None, Some(page_id), Some(e.to_string())))
                            .await;
                    }
                }
            }

            TunnelMessage::DetachPage { request_id, session_id } => {
                let result = sessions.write().remove(&session_id);
                if let Some((_, session_info)) = result {
                    // Emit session detached event
                    if let Some(handle) = app_handle {
                        let _ = handle.emit("tunnel-session-detached", session_info);
                    }
                    // Send detach_result with success
                    let _ = tx
                        .send(TunnelMessage::detach_result(request_id, true, session_id, None))
                        .await;
                } else {
                    // Session not found
                    let _ = tx
                        .send(TunnelMessage::detach_result(
                            request_id,
                            false,
                            session_id,
                            Some("Session not found".to_string()),
                        ))
                        .await;
                }
            }

            TunnelMessage::CreateTarget { request_id, url, browser_id } => {
                // 确定要使用的端口 - 如果指定了 browser_id，从中提取端口
                let port = browser_id
                    .as_ref()
                    .and_then(|bid| {
                        // browser_id 格式: "chrome-{port}"
                        bid.strip_prefix("chrome-")
                            .and_then(|p| p.parse::<u16>().ok())
                    })
                    .unwrap_or(chrome_port);

                // Chrome HTTP API: PUT http://localhost:{port}/json/new?{encoded_url}
                // URL 需要编码，about:blank 特殊处理
                let chrome_url = if url.is_empty() || url == "about:blank" {
                    format!("http://localhost:{}/json/new", port)
                } else {
                    // 简单的 URL 编码 (替换特殊字符)
                    let encoded_url = url
                        .replace(' ', "%20")
                        .replace('#', "%23")
                        .replace('&', "%26")
                        .replace('?', "%3F");
                    format!("http://localhost:{}/json/new?{}", port, encoded_url)
                };
                tracing::info!("Creating new target via Chrome HTTP API: {} (browser_id: {:?})", chrome_url, browser_id);

                match reqwest::Client::new().put(&chrome_url).send().await {
                    Ok(resp) => {
                        if resp.status().is_success() {
                            // Parse the response to get target info
                            match resp.json::<serde_json::Value>().await {
                                Ok(target_info) => {
                                    let target_id = target_info.get("id")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string());
                                    if target_id.is_some() {
                                        tracing::info!("Created new target: {:?}", target_id);
                                        let _ = tx.send(TunnelMessage::create_target_result(
                                            request_id,
                                            true,
                                            target_id,
                                            None,
                                        )).await;
                                    } else {
                                        let _ = tx.send(TunnelMessage::create_target_result(
                                            request_id,
                                            false,
                                            None,
                                            Some("No target ID in response".to_string()),
                                        )).await;
                                    }
                                }
                                Err(e) => {
                                    tracing::error!("Failed to parse create target response: {}", e);
                                    let _ = tx.send(TunnelMessage::create_target_result(
                                        request_id,
                                        false,
                                        None,
                                        Some(format!("Failed to parse response: {}", e)),
                                    )).await;
                                }
                            }
                        } else {
                            let error = format!("HTTP error: {}", resp.status());
                            tracing::error!("Failed to create target: {}", error);
                            let _ = tx.send(TunnelMessage::create_target_result(
                                request_id,
                                false,
                                None,
                                Some(error),
                            )).await;
                        }
                    }
                    Err(e) => {
                        tracing::error!("Failed to create target: {}", e);
                        let _ = tx.send(TunnelMessage::create_target_result(
                            request_id,
                            false,
                            None,
                            Some(e.to_string()),
                        )).await;
                    }
                }
            }

            TunnelMessage::CloseTarget { request_id, target_id, browser_id } => {
                // 确定要使用的端口 - 如果指定了 browser_id，从中提取端口
                let port = browser_id
                    .as_ref()
                    .and_then(|bid| {
                        // browser_id 格式: "chrome-{port}"
                        bid.strip_prefix("chrome-")
                            .and_then(|p| p.parse::<u16>().ok())
                    })
                    .unwrap_or(chrome_port);

                // Chrome HTTP API: GET http://localhost:{port}/json/close/{targetId}
                let chrome_url = format!("http://localhost:{}/json/close/{}", port, target_id);
                tracing::info!("Closing target via Chrome HTTP API: {} (browser_id: {:?})", chrome_url, browser_id);

                match reqwest::Client::new().get(&chrome_url).send().await {
                    Ok(resp) => {
                        if resp.status().is_success() {
                            tracing::info!("Closed target: {}", target_id);
                            let _ = tx.send(TunnelMessage::close_target_result(
                                request_id,
                                true,
                                None,
                            )).await;
                        } else {
                            let error = format!("HTTP error: {}", resp.status());
                            tracing::error!("Failed to close target: {}", error);
                            let _ = tx.send(TunnelMessage::close_target_result(
                                request_id,
                                false,
                                Some(error),
                            )).await;
                        }
                    }
                    Err(e) => {
                        tracing::error!("Failed to close target: {}", e);
                        let _ = tx.send(TunnelMessage::close_target_result(
                            request_id,
                            false,
                            Some(e.to_string()),
                        )).await;
                    }
                }
            }

            TunnelMessage::Cdp {
                session_id,
                direction: CdpDirection::Request,
                payload,
                ..
            } => {
                // Clone the client Arc before dropping the lock to avoid holding lock across await
                let client = sessions.read().get(&session_id).map(|(c, _)| c.clone());
                if let Some(client) = client {
                    if let Ok(request) = serde_json::from_value(payload) {
                        // Send raw request - response will come back via callback
                        let _ = client.send_raw(request).await;
                    }
                } else {
                    // Session not found - send error response
                    tracing::warn!("CDP request for unknown session: {}", session_id);
                    // Extract request id from payload to include in error
                    let request_id = payload.get("id").and_then(|v| v.as_u64());
                    if let Some(req_id) = request_id {
                        let error_payload = serde_json::json!({
                            "id": req_id,
                            "error": {
                                "code": -32600,
                                "message": format!("Session not found: {}", session_id)
                            }
                        });
                        let _ = tx.send(TunnelMessage::cdp_response(&session_id, error_payload)).await;
                    }
                }
            }

            _ => {
                tracing::debug!("Unhandled tunnel message: {:?}", msg);
            }
        }
    }
}

/// Status for IPC
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelStatus {
    pub connected: bool,
    pub reconnecting: bool,
    pub reconnect_attempts: u32,
    pub next_retry_ms: u64,
    pub bridge_id: Option<String>,
    pub server_url: Option<String>,
    pub latency_ms: Option<u64>,
}

impl From<TunnelState> for TunnelStatus {
    fn from(state: TunnelState) -> Self {
        Self {
            connected: state.connected,
            reconnecting: state.reconnecting,
            reconnect_attempts: state.reconnect_attempts,
            next_retry_ms: state.next_retry_ms,
            bridge_id: state.bridge_id,
            server_url: state.server_url,
            latency_ms: state.latency_ms,
        }
    }
}
