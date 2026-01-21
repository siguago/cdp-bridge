use futures_util::{SinkExt, StreamExt};
use parking_lot::RwLock;
use prost::Message;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};

use crate::chrome::ChromeManager;
use crate::config::AppConfig;
use crate::error::{AppError, Result};
use crate::proto::{
    tunnel_message::Payload, Auth, AuthResult, ChromeRegistered, Close, CloseReason, Connect,
    ConnectAck, Data, Heartbeat, HeartbeatAck, RegisterChrome, TunnelMessage, UnregisterChrome,
};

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

/// Chrome instance registration info
#[derive(Debug, Clone)]
struct ChromeRegistration {
    chrome_id: String,
    host: String,
    port: u16,
    local_port: Option<u32>,
}

/// Active TCP connection to Chrome
struct TcpConnection {
    connection_id: String,
    #[allow(dead_code)]
    chrome_id: String,
    tx: mpsc::Sender<Vec<u8>>,
}

/// Parameters for reconnection
#[derive(Clone)]
struct ReconnectParams {
    server_url: String,
    auth_key: String,
    bridge_name: String,
    app_handle: Option<AppHandle>,
    chrome_manager: Option<Arc<ChromeManager>>,
    config: Option<Arc<RwLock<AppConfig>>>,
}

pub struct TunnelClient {
    state: Arc<RwLock<TunnelState>>,
    sender: Arc<RwLock<Option<mpsc::Sender<TunnelMessage>>>>,
    chrome_registrations: Arc<RwLock<HashMap<String, ChromeRegistration>>>,
    tcp_connections: Arc<RwLock<HashMap<String, TcpConnection>>>,
    shutdown: Arc<RwLock<Option<mpsc::Sender<()>>>>,
    manually_disconnected: Arc<RwLock<bool>>,
    reconnect_params: Arc<RwLock<Option<ReconnectParams>>>,
}

impl TunnelClient {
    pub fn new() -> Self {
        Self {
            state: Arc::new(RwLock::new(TunnelState::default())),
            sender: Arc::new(RwLock::new(None)),
            chrome_registrations: Arc::new(RwLock::new(HashMap::new())),
            tcp_connections: Arc::new(RwLock::new(HashMap::new())),
            shutdown: Arc::new(RwLock::new(None)),
            manually_disconnected: Arc::new(RwLock::new(false)),
            reconnect_params: Arc::new(RwLock::new(None)),
        }
    }

    /// Connect to the tunnel server
    pub async fn connect(
        &self,
        server_url: &str,
        auth_key: &str,
        bridge_name: &str,
        app_handle: Option<AppHandle>,
        chrome_manager: Option<Arc<ChromeManager>>,
        config: Option<Arc<RwLock<AppConfig>>>,
    ) -> Result<()> {
        // Reset manually_disconnected flag for new connection
        *self.manually_disconnected.write() = false;

        // Disconnect existing connection first
        let shutdown_tx = self.shutdown.write().take();
        if let Some(tx) = shutdown_tx {
            let _ = tx.send(()).await;
        }

        // Store reconnect params
        let params = ReconnectParams {
            server_url: server_url.to_string(),
            auth_key: auth_key.to_string(),
            bridge_name: bridge_name.to_string(),
            app_handle: app_handle.clone(),
            chrome_manager: chrome_manager.clone(),
            config: config.clone(),
        };
        *self.reconnect_params.write() = Some(params.clone());

        // Perform the actual connection
        self.connect_internal(params).await
    }

    /// Internal connection method
    async fn connect_internal(&self, params: ReconnectParams) -> Result<()> {
        // Clean up state
        *self.sender.write() = None;
        self.chrome_registrations.write().clear();
        self.tcp_connections.write().clear();

        tracing::info!("Connecting to tunnel server: {}", params.server_url);

        let (ws_stream, _) = connect_async(&params.server_url)
            .await
            .map_err(|e| {
                tracing::error!("WebSocket connection failed: {}", e);
                AppError::TunnelConnectionFailed(e.to_string())
            })?;

        tracing::info!("WebSocket connected, sending auth...");
        let (mut write, mut read) = ws_stream.split();

        // Send authentication
        let auth_msg = TunnelMessage {
            payload: Some(Payload::Auth(Auth {
                key: params.auth_key.clone(),
                bridge_name: params.bridge_name.clone(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                timestamp: current_timestamp(),
            })),
        };
        let auth_bytes = auth_msg.encode_to_vec();
        tracing::debug!("Auth message size: {} bytes", auth_bytes.len());
        write
            .send(WsMessage::Binary(auth_bytes.into()))
            .await
            .map_err(|e| {
                tracing::error!("Failed to send auth: {}", e);
                AppError::TunnelConnectionFailed(e.to_string())
            })?;
        tracing::info!("Auth sent, waiting for response...");

        // Wait for auth response
        let auth_response = tokio::time::timeout(Duration::from_secs(10), read.next())
            .await
            .map_err(|_| {
                tracing::error!("Auth timeout - no response within 10 seconds");
                AppError::TunnelAuthFailed("Authentication timeout".to_string())
            })?
            .ok_or_else(|| {
                tracing::error!("Connection closed before auth response");
                AppError::TunnelAuthFailed("Connection closed".to_string())
            })?
            .map_err(|e| {
                tracing::error!("WebSocket error during auth: {}", e);
                AppError::TunnelAuthFailed(e.to_string())
            })?;

        tracing::debug!("Received auth response");
        let auth_result = match auth_response {
            WsMessage::Binary(data) => {
                tracing::debug!("Response size: {} bytes", data.len());
                TunnelMessage::decode(data.as_ref()).map_err(|e| {
                    tracing::error!("Failed to decode auth response: {}", e);
                    AppError::TunnelAuthFailed(e.to_string())
                })?
            }
            other => {
                tracing::error!("Unexpected response type: {:?}", other);
                return Err(AppError::TunnelAuthFailed("Invalid response".to_string()));
            }
        };

        match auth_result.payload {
            Some(Payload::AuthResult(AuthResult {
                success: true,
                bridge_id,
                ..
            })) => {
                let mut state = self.state.write();
                state.connected = true;
                state.reconnecting = false;
                state.reconnect_attempts = 0;
                state.next_retry_ms = 0;
                state.bridge_id = Some(bridge_id.clone());
                state.server_url = Some(params.server_url.clone());
                tracing::info!("Authenticated successfully, bridge_id: {}", bridge_id);
            }
            Some(Payload::AuthResult(AuthResult {
                success: false,
                error,
                ..
            })) => {
                return Err(AppError::TunnelAuthFailed(error));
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

        // Clone for spawned task
        let state = self.state.clone();
        let chrome_registrations = self.chrome_registrations.clone();
        let tcp_connections = self.tcp_connections.clone();
        let manually_disconnected = self.manually_disconnected.clone();
        let app_handle_clone = params.app_handle.clone();
        let sender_clone = self.sender.clone();
        let reconnect_params = self.reconnect_params.clone();
        let shutdown_arc = self.shutdown.clone();

        // Register Chrome instances after authentication
        if let Some(ref manager) = params.chrome_manager {
            if let Some(ref config) = params.config {
                let instances = config.read().chrome_instances.clone();
                for instance in instances {
                    if manager.is_instance_running(&instance.id) {
                        let chrome_id = format!("chrome-{}", instance.port);
                        let reg_msg = TunnelMessage {
                            payload: Some(Payload::RegisterChrome(RegisterChrome {
                                chrome_id: chrome_id.clone(),
                                host: "127.0.0.1".to_string(),
                                port: instance.port as u32,
                            })),
                        };
                        let reg_bytes = reg_msg.encode_to_vec();
                        if write.send(WsMessage::Binary(reg_bytes.into())).await.is_ok() {
                            tracing::info!("Registered Chrome instance: {}", chrome_id);
                            self.chrome_registrations.write().insert(
                                chrome_id.clone(),
                                ChromeRegistration {
                                    chrome_id,
                                    host: "127.0.0.1".to_string(),
                                    port: instance.port,
                                    local_port: None,
                                },
                            );
                        }
                    }
                }
            }
        }

        // Emit connected event
        if let Some(ref handle) = params.app_handle {
            let _ = handle.emit("tunnel-connected", serde_json::json!({}));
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
                        let msg = TunnelMessage {
                            payload: Some(Payload::Heartbeat(Heartbeat {
                                timestamp: current_timestamp(),
                                chrome_status: vec![],
                            })),
                        };
                        let bytes = msg.encode_to_vec();
                        if write.send(WsMessage::Binary(bytes.into())).await.is_err() {
                            disconnect_reason = Some("Failed to send heartbeat".to_string());
                            break;
                        }
                    }

                    // Outgoing messages
                    Some(msg) = rx.recv() => {
                        let bytes = msg.encode_to_vec();
                        if write.send(WsMessage::Binary(bytes.into())).await.is_err() {
                            disconnect_reason = Some("Failed to send message".to_string());
                            break;
                        }
                    }

                    // Incoming messages
                    Some(result) = read.next() => {
                        match result {
                            Ok(WsMessage::Binary(data)) => {
                                if let Ok(msg) = TunnelMessage::decode(data.as_ref()) {
                                    Self::handle_message(
                                        msg,
                                        &sender_clone,
                                        &state,
                                        &chrome_registrations,
                                        &tcp_connections,
                                    ).await;
                                } else {
                                    tracing::warn!("Failed to parse tunnel message");
                                }
                            }
                            Ok(WsMessage::Close(_)) => {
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

            // Close all TCP connections
            tcp_connections.write().clear();

            // Check if we should reconnect
            let should_reconnect = !*manually_disconnected.read();
            if should_reconnect {
                // Emit connection lost event
                if let Some(ref handle) = app_handle_clone {
                    let _ = handle.emit(
                        "tunnel-connection-lost",
                        serde_json::json!({
                            "error": disconnect_reason.unwrap_or_else(|| "Unknown".to_string())
                        }),
                    );
                }

                // Start reconnection loop
                Self::reconnect_loop(
                    state,
                    sender_clone,
                    chrome_registrations,
                    tcp_connections,
                    manually_disconnected,
                    reconnect_params,
                    shutdown_arc,
                    app_handle_clone,
                ).await;
            }
        });

        Ok(())
    }

    /// Reconnection loop with exponential backoff
    async fn reconnect_loop(
        state: Arc<RwLock<TunnelState>>,
        sender: Arc<RwLock<Option<mpsc::Sender<TunnelMessage>>>>,
        chrome_registrations: Arc<RwLock<HashMap<String, ChromeRegistration>>>,
        tcp_connections: Arc<RwLock<HashMap<String, TcpConnection>>>,
        manually_disconnected: Arc<RwLock<bool>>,
        reconnect_params: Arc<RwLock<Option<ReconnectParams>>>,
        shutdown: Arc<RwLock<Option<mpsc::Sender<()>>>>,
        app_handle: Option<AppHandle>,
    ) {
        // Update state to reconnecting
        {
            let mut s = state.write();
            s.reconnecting = true;
            s.reconnect_attempts = 0;
        }

        let mut delay_ms: u64 = 1000;
        const MAX_DELAY_MS: u64 = 30000;

        loop {
            if *manually_disconnected.read() {
                tracing::info!("Manual disconnect detected, stopping reconnect loop");
                break;
            }

            let params = reconnect_params.read().clone();
            let params = match params {
                Some(p) => p,
                None => {
                    tracing::error!("No reconnect params available");
                    break;
                }
            };

            {
                let mut s = state.write();
                s.reconnect_attempts += 1;
                s.next_retry_ms = delay_ms;
            }

            let attempts = state.read().reconnect_attempts;
            tracing::info!("Reconnection attempt {} in {}ms", attempts, delay_ms);

            // Emit reconnecting event
            if let Some(ref handle) = app_handle {
                let _ = handle.emit(
                    "tunnel-reconnecting",
                    serde_json::json!({
                        "attempts": attempts,
                        "nextRetryMs": delay_ms
                    }),
                );
            }

            // Wait before reconnect
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;

            if *manually_disconnected.read() {
                break;
            }

            // Try to reconnect
            tracing::info!("Attempting to reconnect...");

            // Clean up state
            *sender.write() = None;
            chrome_registrations.write().clear();
            tcp_connections.write().clear();

            match connect_async(&params.server_url).await {
                Ok((ws_stream, _)) => {
                    let (mut write, mut read) = ws_stream.split();

                    // Send authentication
                    let auth_msg = TunnelMessage {
                        payload: Some(Payload::Auth(Auth {
                            key: params.auth_key.clone(),
                            bridge_name: params.bridge_name.clone(),
                            version: env!("CARGO_PKG_VERSION").to_string(),
                            timestamp: current_timestamp(),
                        })),
                    };
                    let auth_bytes = auth_msg.encode_to_vec();

                    if write.send(WsMessage::Binary(auth_bytes.into())).await.is_err() {
                        tracing::warn!("Failed to send auth during reconnect");
                        delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                        continue;
                    }

                    // Wait for auth response
                    let auth_response = match tokio::time::timeout(
                        Duration::from_secs(10),
                        read.next()
                    ).await {
                        Ok(Some(Ok(WsMessage::Binary(data)))) => {
                            match TunnelMessage::decode(data.as_ref()) {
                                Ok(msg) => msg,
                                Err(_) => {
                                    delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                                    continue;
                                }
                            }
                        }
                        _ => {
                            delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                            continue;
                        }
                    };

                    match auth_response.payload {
                        Some(Payload::AuthResult(AuthResult {
                            success: true,
                            bridge_id,
                            ..
                        })) => {
                            {
                                let mut s = state.write();
                                s.connected = true;
                                s.reconnecting = false;
                                s.reconnect_attempts = 0;
                                s.next_retry_ms = 0;
                                s.bridge_id = Some(bridge_id.clone());
                                s.server_url = Some(params.server_url.clone());
                            }
                            tracing::info!("Re-authenticated successfully, bridge_id: {}", bridge_id);

                            // Create message channels
                            let (tx, mut rx) = mpsc::channel::<TunnelMessage>(100);
                            let (shutdown_tx, mut shutdown_rx) = mpsc::channel::<()>(1);

                            *sender.write() = Some(tx.clone());
                            *shutdown.write() = Some(shutdown_tx);

                            // Re-register Chrome instances
                            if let Some(ref manager) = params.chrome_manager {
                                if let Some(ref config) = params.config {
                                    let instances = config.read().chrome_instances.clone();
                                    for instance in instances {
                                        if manager.is_instance_running(&instance.id) {
                                            let chrome_id = format!("chrome-{}", instance.port);
                                            let reg_msg = TunnelMessage {
                                                payload: Some(Payload::RegisterChrome(RegisterChrome {
                                                    chrome_id: chrome_id.clone(),
                                                    host: "127.0.0.1".to_string(),
                                                    port: instance.port as u32,
                                                })),
                                            };
                                            let reg_bytes = reg_msg.encode_to_vec();
                                            if write.send(WsMessage::Binary(reg_bytes.into())).await.is_ok() {
                                                tracing::info!("Re-registered Chrome instance: {}", chrome_id);
                                                chrome_registrations.write().insert(
                                                    chrome_id.clone(),
                                                    ChromeRegistration {
                                                        chrome_id,
                                                        host: "127.0.0.1".to_string(),
                                                        port: instance.port,
                                                        local_port: None,
                                                    },
                                                );
                                            }
                                        }
                                    }
                                }
                            }

                            // Emit reconnected event
                            if let Some(ref handle) = app_handle {
                                let _ = handle.emit("tunnel-reconnected", serde_json::json!({}));
                            }

                            // Clone for inner loop
                            let state_inner = state.clone();
                            let sender_inner = sender.clone();
                            let chrome_registrations_inner = chrome_registrations.clone();
                            let tcp_connections_inner = tcp_connections.clone();
                            let manually_disconnected_inner = manually_disconnected.clone();
                            let reconnect_params_inner = reconnect_params.clone();
                            let shutdown_inner = shutdown.clone();
                            let app_handle_inner = app_handle.clone();

                            // Run message loop (this will block until disconnected)
                            let mut heartbeat_interval = tokio::time::interval(Duration::from_secs(30));
                            let mut disconnect_reason: Option<String> = None;

                            loop {
                                tokio::select! {
                                    _ = shutdown_rx.recv() => {
                                        tracing::info!("Tunnel shutdown signal received");
                                        break;
                                    }

                                    _ = heartbeat_interval.tick() => {
                                        let msg = TunnelMessage {
                                            payload: Some(Payload::Heartbeat(Heartbeat {
                                                timestamp: current_timestamp(),
                                                chrome_status: vec![],
                                            })),
                                        };
                                        let bytes = msg.encode_to_vec();
                                        if write.send(WsMessage::Binary(bytes.into())).await.is_err() {
                                            disconnect_reason = Some("Failed to send heartbeat".to_string());
                                            break;
                                        }
                                    }

                                    Some(msg) = rx.recv() => {
                                        let bytes = msg.encode_to_vec();
                                        if write.send(WsMessage::Binary(bytes.into())).await.is_err() {
                                            disconnect_reason = Some("Failed to send message".to_string());
                                            break;
                                        }
                                    }

                                    Some(result) = read.next() => {
                                        match result {
                                            Ok(WsMessage::Binary(data)) => {
                                                if let Ok(msg) = TunnelMessage::decode(data.as_ref()) {
                                                    Self::handle_message(
                                                        msg,
                                                        &sender_inner,
                                                        &state_inner,
                                                        &chrome_registrations_inner,
                                                        &tcp_connections_inner,
                                                    ).await;
                                                }
                                            }
                                            Ok(WsMessage::Close(_)) => {
                                                disconnect_reason = Some("Server closed connection".to_string());
                                                break;
                                            }
                                            Err(e) => {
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
                                let mut s = state_inner.write();
                                s.connected = false;
                                s.bridge_id = None;
                            }
                            tcp_connections_inner.write().clear();

                            // Check if we should continue reconnecting
                            if *manually_disconnected_inner.read() {
                                return;
                            }

                            // Emit connection lost
                            if let Some(ref handle) = app_handle_inner {
                                let _ = handle.emit(
                                    "tunnel-connection-lost",
                                    serde_json::json!({
                                        "error": disconnect_reason.unwrap_or_else(|| "Unknown".to_string())
                                    }),
                                );
                            }

                            // Continue reconnection loop with reset delay
                            delay_ms = 1000;
                        }
                        _ => {
                            tracing::warn!("Auth failed during reconnect");
                            delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("Reconnection failed: {}", e);
                    delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                }
            }
        }

        {
            let mut s = state.write();
            s.reconnecting = false;
            s.reconnect_attempts = 0;
            s.next_retry_ms = 0;
        }
    }

    /// Handle incoming tunnel message
    async fn handle_message(
        msg: TunnelMessage,
        sender: &Arc<RwLock<Option<mpsc::Sender<TunnelMessage>>>>,
        state: &Arc<RwLock<TunnelState>>,
        chrome_registrations: &Arc<RwLock<HashMap<String, ChromeRegistration>>>,
        tcp_connections: &Arc<RwLock<HashMap<String, TcpConnection>>>,
    ) {
        match msg.payload {
            Some(Payload::HeartbeatAck(HeartbeatAck {
                timestamp,
                server_time: _,
            })) => {
                let now = current_timestamp();
                let mut state = state.write();
                state.last_heartbeat = Some(now);
                state.latency_ms = Some(now.saturating_sub(timestamp));
            }

            Some(Payload::ChromeRegistered(ChromeRegistered {
                chrome_id,
                local_port,
                success,
                error,
            })) => {
                if success {
                    if let Some(reg) = chrome_registrations.write().get_mut(&chrome_id) {
                        reg.local_port = Some(local_port);
                    }
                    tracing::info!(
                        "Chrome registered: {} → server port {}",
                        chrome_id,
                        local_port
                    );
                } else {
                    tracing::error!("Failed to register Chrome {}: {}", chrome_id, error);
                }
            }

            Some(Payload::Connect(Connect {
                connection_id,
                chrome_id,
            })) => {
                // Server wants us to connect to a Chrome instance
                let reg = chrome_registrations.read().get(&chrome_id).cloned();

                if let Some(reg) = reg {
                    // Spawn TCP connection task
                    let sender_clone = sender.clone();
                    let tcp_connections_clone = tcp_connections.clone();
                    let conn_id = connection_id.clone();

                    tokio::spawn(async move {
                        match TcpStream::connect(format!("{}:{}", reg.host, reg.port)).await {
                            Ok(stream) => {
                                // Send ConnectAck success
                                let tx = sender_clone.read().clone();
                                if let Some(tx) = tx {
                                    let ack = TunnelMessage {
                                        payload: Some(Payload::ConnectAck(ConnectAck {
                                            connection_id: conn_id.clone(),
                                            success: true,
                                            error: String::new(),
                                        })),
                                    };
                                    let _ = tx.send(ack).await;
                                }

                                // Handle TCP connection
                                Self::handle_tcp_connection(
                                    conn_id,
                                    stream,
                                    sender_clone,
                                    tcp_connections_clone,
                                )
                                .await;
                            }
                            Err(e) => {
                                tracing::error!(
                                    "Failed to connect to Chrome {}: {}",
                                    chrome_id,
                                    e
                                );
                                let tx = sender_clone.read().clone();
                                if let Some(tx) = tx {
                                    let ack = TunnelMessage {
                                        payload: Some(Payload::ConnectAck(ConnectAck {
                                            connection_id: conn_id,
                                            success: false,
                                            error: e.to_string(),
                                        })),
                                    };
                                    let _ = tx.send(ack).await;
                                }
                            }
                        }
                    });
                } else {
                    tracing::warn!("Connect request for unknown Chrome: {}", chrome_id);
                    let tx = sender.read().clone();
                    if let Some(tx) = tx {
                        let ack = TunnelMessage {
                            payload: Some(Payload::ConnectAck(ConnectAck {
                                connection_id,
                                success: false,
                                error: "Chrome not registered".to_string(),
                            })),
                        };
                        let _ = tx.send(ack).await;
                    }
                }
            }

            Some(Payload::Data(Data {
                connection_id,
                data,
            })) => {
                // Forward data to TCP connection
                let tx = tcp_connections.read().get(&connection_id).map(|c| c.tx.clone());
                if let Some(tx) = tx {
                    let _ = tx.send(data).await;
                }
            }

            Some(Payload::Close(Close {
                connection_id,
                reason,
            })) => {
                // Close TCP connection
                tcp_connections.write().remove(&connection_id);
                tracing::debug!(
                    "Connection {} closed by server: {:?}",
                    connection_id,
                    reason
                );
            }

            _ => {
                tracing::debug!("Unhandled tunnel message");
            }
        }
    }

    /// Handle a TCP connection to Chrome
    async fn handle_tcp_connection(
        connection_id: String,
        stream: TcpStream,
        sender: Arc<RwLock<Option<mpsc::Sender<TunnelMessage>>>>,
        tcp_connections: Arc<RwLock<HashMap<String, TcpConnection>>>,
    ) {
        let (mut read_half, mut write_half) = stream.into_split();

        // Create channel for sending data to Chrome
        let (tx, mut rx) = mpsc::channel::<Vec<u8>>(100);

        // Store connection
        tcp_connections.write().insert(
            connection_id.clone(),
            TcpConnection {
                connection_id: connection_id.clone(),
                chrome_id: String::new(),
                tx,
            },
        );

        let conn_id_read = connection_id.clone();
        let sender_read = sender.clone();
        let tcp_connections_read = tcp_connections.clone();

        // Spawn read task (Chrome → Server)
        let read_task = tokio::spawn(async move {
            let mut buf = vec![0u8; 65536];
            loop {
                match read_half.read(&mut buf).await {
                    Ok(0) => break, // EOF
                    Ok(n) => {
                        // Send data to server
                        let tx = sender_read.read().clone();
                        if let Some(tx) = tx {
                            let msg = TunnelMessage {
                                payload: Some(Payload::Data(Data {
                                    connection_id: conn_id_read.clone(),
                                    data: buf[..n].to_vec(),
                                })),
                            };
                            if tx.send(msg).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        tracing::debug!("TCP read error: {}", e);
                        break;
                    }
                }
            }

            // Send Close to server
            let tx = sender_read.read().clone();
            if let Some(tx) = tx {
                let msg = TunnelMessage {
                    payload: Some(Payload::Close(Close {
                        connection_id: conn_id_read.clone(),
                        reason: CloseReason::Normal as i32,
                    })),
                };
                let _ = tx.send(msg).await;
            }

            // Remove connection
            tcp_connections_read.write().remove(&conn_id_read);
        });

        // Spawn write task (Server → Chrome)
        let write_task = tokio::spawn(async move {
            while let Some(data) = rx.recv().await {
                if write_half.write_all(&data).await.is_err() {
                    break;
                }
            }
        });

        // Wait for both tasks
        let _ = tokio::join!(read_task, write_task);
    }

    /// Disconnect from the tunnel server
    pub async fn disconnect(&self) -> Result<()> {
        *self.manually_disconnected.write() = true;

        let shutdown_tx = self.shutdown.write().take();
        if let Some(tx) = shutdown_tx {
            let _ = tx.send(()).await;
        }

        *self.sender.write() = None;
        self.chrome_registrations.write().clear();
        self.tcp_connections.write().clear();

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

    /// Register a Chrome instance
    pub async fn register_chrome(&self, chrome_id: &str, host: &str, port: u16) -> Result<()> {
        let sender = self.sender.read().clone();
        if let Some(tx) = sender {
            let msg = TunnelMessage {
                payload: Some(Payload::RegisterChrome(RegisterChrome {
                    chrome_id: chrome_id.to_string(),
                    host: host.to_string(),
                    port: port as u32,
                })),
            };
            tx.send(msg)
                .await
                .map_err(|_| AppError::TunnelConnectionFailed("Channel closed".to_string()))?;

            self.chrome_registrations.write().insert(
                chrome_id.to_string(),
                ChromeRegistration {
                    chrome_id: chrome_id.to_string(),
                    host: host.to_string(),
                    port,
                    local_port: None,
                },
            );
            Ok(())
        } else {
            Err(AppError::TunnelNotConnected)
        }
    }

    /// Unregister a Chrome instance
    pub async fn unregister_chrome(&self, chrome_id: &str) -> Result<()> {
        let sender = self.sender.read().clone();
        if let Some(tx) = sender {
            let msg = TunnelMessage {
                payload: Some(Payload::UnregisterChrome(UnregisterChrome {
                    chrome_id: chrome_id.to_string(),
                })),
            };
            tx.send(msg)
                .await
                .map_err(|_| AppError::TunnelConnectionFailed("Channel closed".to_string()))?;

            // Remove from local registrations
            self.chrome_registrations.write().remove(chrome_id);
            tracing::info!("Unregistered Chrome instance: {}", chrome_id);
            Ok(())
        } else {
            // Not connected, just clean up local state
            self.chrome_registrations.write().remove(chrome_id);
            Ok(())
        }
    }
}

fn current_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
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
