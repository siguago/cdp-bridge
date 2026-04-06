use futures_util::{SinkExt, StreamExt};
use parking_lot::RwLock;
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
use crate::protocol;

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
    pub state_version: u64,
}

/// Chrome instance registration info
#[derive(Debug, Clone)]
struct ChromeRegistration {
    chrome_id: String,
    host: String,
    port: u16,
    user_data_dir: String,
    local_port: Option<u32>,
}

/// Active TCP connection to Chrome
struct TcpConnection {
    #[allow(dead_code)]
    connection_id: String,
    tx: mpsc::Sender<Vec<u8>>,
}

/// Outgoing message: either a JSON message or raw binary bytes
enum OutMsg {
    Bytes(Vec<u8>),
}

/// Parameters for reconnection
#[derive(Clone)]
struct ReconnectParams {
    server_url: String,
    auth_key: String,
    bridge_name: String,
    machine_uuid: String,
    app_handle: Option<AppHandle>,
    chrome_manager: Option<Arc<ChromeManager>>,
    config: Option<Arc<RwLock<AppConfig>>>,
}

pub struct TunnelClient {
    state: Arc<RwLock<TunnelState>>,
    sender: Arc<RwLock<Option<mpsc::Sender<OutMsg>>>>,
    chrome_registrations: Arc<RwLock<HashMap<String, ChromeRegistration>>>,
    tcp_connections: Arc<RwLock<HashMap<String, TcpConnection>>>,
    shutdown: Arc<RwLock<Option<mpsc::Sender<()>>>>,
    manually_disconnected: Arc<RwLock<bool>>,
    reconnect_params: Arc<RwLock<Option<ReconnectParams>>>,
    /// Generation counter — incremented on each connect() call to invalidate stale reconnect loops.
    generation: Arc<RwLock<u64>>,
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
            generation: Arc::new(RwLock::new(0)),
        }
    }

    /// Connect to the tunnel server
    pub async fn connect(
        &self,
        server_url: &str,
        auth_key: &str,
        bridge_name: &str,
        machine_uuid: &str,
        app_handle: Option<AppHandle>,
        chrome_manager: Option<Arc<ChromeManager>>,
        config: Option<Arc<RwLock<AppConfig>>>,
    ) -> Result<()> {
        // Increment generation to invalidate any running reconnect loop
        let new_gen = {
            let mut g = self.generation.write();
            *g += 1;
            *g
        };

        // Disconnect existing connection
        let shutdown_tx = self.shutdown.write().take();
        if let Some(tx) = shutdown_tx {
            let _ = tx.send(()).await;
        }

        // Safe to reset now — stale loop will see wrong generation and exit
        *self.manually_disconnected.write() = false;

        // Store reconnect params
        let params = ReconnectParams {
            server_url: server_url.to_string(),
            auth_key: auth_key.to_string(),
            bridge_name: bridge_name.to_string(),
            machine_uuid: machine_uuid.to_string(),
            app_handle: app_handle.clone(),
            chrome_manager: chrome_manager.clone(),
            config: config.clone(),
        };
        *self.reconnect_params.write() = Some(params.clone());

        // Perform the actual connection
        self.connect_internal(params, new_gen).await
    }

    /// Internal connection method
    async fn connect_internal(&self, params: ReconnectParams, gen: u64) -> Result<()> {
        // Clean up all previous state completely
        *self.sender.write() = None;
        self.chrome_registrations.write().clear();
        self.tcp_connections.write().clear();

        // Reset state flags
        {
            let mut state = self.state.write();
            state.connected = false;
            state.reconnecting = false;
            state.reconnect_attempts = 0;
            state.next_retry_ms = 0;
            state.bridge_id = None;
            state.last_heartbeat = None;
            state.latency_ms = None;
        }

        tracing::info!("Connecting to tunnel server: {}", params.server_url);

        let (ws_stream, _) = connect_async(&params.server_url)
            .await
            .map_err(|e| {
                tracing::error!("WebSocket connection failed: {}", e);
                AppError::TunnelConnectionFailed(e.to_string())
            })?;

        tracing::info!("WebSocket connected, sending auth...");
        let (mut write, mut read) = ws_stream.split();

        // Send authentication with HMAC signature
        let timestamp = current_timestamp();
        let nonce = generate_nonce();
        let signature = generate_hmac_signature(
            &params.auth_key,
            &nonce,
            timestamp,
            &params.bridge_name,
        );
        let auth_bytes = protocol::encode(protocol::MSG_AUTH, &protocol::Auth {
            key: signature,
            bridge_name: params.bridge_name.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            timestamp,
            nonce,
            machine_id: get_machine_id(),
        });
        write
            .send(WsMessage::Binary(auth_bytes.into()))
            .await
            .map_err(|e| AppError::TunnelConnectionFailed(e.to_string()))?;
        tracing::info!("Auth sent, waiting for response...");

        // Wait for auth response
        let auth_response = tokio::time::timeout(Duration::from_secs(10), read.next())
            .await
            .map_err(|_| AppError::TunnelAuthFailed("Authentication timeout".to_string()))?
            .ok_or_else(|| AppError::TunnelAuthFailed("Connection closed".to_string()))?
            .map_err(|e| AppError::TunnelAuthFailed(e.to_string()))?;

        let auth_result: protocol::AuthResult = match auth_response {
            WsMessage::Binary(data) => {
                let (msg_type, payload) = protocol::decode(&data)
                    .ok_or_else(|| AppError::TunnelAuthFailed("Empty response".to_string()))?;
                if msg_type != protocol::MSG_AUTH_RESULT {
                    return Err(AppError::TunnelAuthFailed("Unexpected response type".to_string()));
                }
                serde_json::from_slice(payload)
                    .map_err(|e| AppError::TunnelAuthFailed(e.to_string()))?
            }
            _ => return Err(AppError::TunnelAuthFailed("Invalid response".to_string())),
        };

        if !auth_result.success {
            return Err(AppError::TunnelAuthFailed(auth_result.error));
        }

        {
            let mut state = self.state.write();
            state.connected = true;
            state.reconnecting = false;
            state.reconnect_attempts = 0;
            state.next_retry_ms = 0;
            state.bridge_id = Some(auth_result.bridge_id.clone());
            state.server_url = Some(params.server_url.clone());
        }
        tracing::info!("Authenticated successfully, bridge_id: {}", auth_result.bridge_id);

        // Create message channels
        let (tx, rx) = mpsc::channel::<OutMsg>(100);
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>(1);

        *self.sender.write() = Some(tx.clone());
        *self.shutdown.write() = Some(shutdown_tx);

        // Register Chrome instances after authentication
        self.register_running_chromes(&params, &mut write).await;

        // Emit connected event
        if let Some(ref handle) = params.app_handle {
            let _ = handle.emit("tunnel-connected", serde_json::json!({}));
        }

        // Clone shared state for spawned task
        let state = self.state.clone();
        let chrome_registrations = self.chrome_registrations.clone();
        let tcp_connections = self.tcp_connections.clone();
        let manually_disconnected = self.manually_disconnected.clone();
        let sender_clone = self.sender.clone();
        let reconnect_params = self.reconnect_params.clone();
        let shutdown_arc = self.shutdown.clone();
        let generation = self.generation.clone();
        let app_handle_clone = params.app_handle.clone();

        // Spawn message handling task
        tokio::spawn(async move {
            let disconnect_reason = Self::run_message_loop(
                &mut write, &mut read, rx, shutdown_rx,
                &sender_clone, &state, &chrome_registrations, &tcp_connections,
            ).await;

            // Update state on disconnect
            {
                let mut s = state.write();
                s.connected = false;
                s.bridge_id = None;
            }
            tcp_connections.write().clear();

            // Check if we should reconnect (not manual disconnect, same generation)
            let should_reconnect = !*manually_disconnected.read() && *generation.read() == gen;
            if should_reconnect {
                if let Some(ref handle) = app_handle_clone {
                    let _ = handle.emit(
                        "tunnel-connection-lost",
                        serde_json::json!({
                            "error": disconnect_reason.unwrap_or_else(|| "Unknown".to_string())
                        }),
                    );
                }

                Self::reconnect_loop(
                    gen, state, sender_clone, chrome_registrations, tcp_connections,
                    manually_disconnected, reconnect_params, shutdown_arc, generation,
                    app_handle_clone,
                ).await;
            }
        });

        Ok(())
    }

    /// Unified message loop — used for both initial connection and reconnections.
    /// Returns the disconnect reason (if any).
    async fn run_message_loop(
        write: &mut futures_util::stream::SplitSink<
            tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
            WsMessage,
        >,
        read: &mut futures_util::stream::SplitStream<
            tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
        >,
        mut rx: mpsc::Receiver<OutMsg>,
        mut shutdown_rx: mpsc::Receiver<()>,
        sender: &Arc<RwLock<Option<mpsc::Sender<OutMsg>>>>,
        state: &Arc<RwLock<TunnelState>>,
        chrome_registrations: &Arc<RwLock<HashMap<String, ChromeRegistration>>>,
        tcp_connections: &Arc<RwLock<HashMap<String, TcpConnection>>>,
    ) -> Option<String> {
        let mut heartbeat_interval = tokio::time::interval(Duration::from_secs(30));
        let mut disconnect_reason: Option<String> = None;

        loop {
            tokio::select! {
                _ = shutdown_rx.recv() => {
                    tracing::info!("Tunnel shutdown signal received");
                    break;
                }

                _ = heartbeat_interval.tick() => {
                    let bytes = protocol::encode(protocol::MSG_HEARTBEAT, &protocol::Heartbeat {
                        timestamp: current_timestamp(),
                        chrome_status: vec![],
                    });
                    if write.send(WsMessage::Binary(bytes.into())).await.is_err() {
                        disconnect_reason = Some("Failed to send heartbeat".to_string());
                        break;
                    }
                }

                Some(msg) = rx.recv() => {
                    let OutMsg::Bytes(bytes) = msg;
                    if write.send(WsMessage::Binary(bytes.into())).await.is_err() {
                        disconnect_reason = Some("Failed to send message".to_string());
                        break;
                    }
                }

                Some(result) = read.next() => {
                    match result {
                        Ok(WsMessage::Binary(data)) => {
                            Self::handle_message(
                                &data,
                                sender,
                                state,
                                chrome_registrations,
                                tcp_connections,
                            ).await;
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

        disconnect_reason
    }

    /// Reconnection loop with exponential backoff
    async fn reconnect_loop(
        my_gen: u64,
        state: Arc<RwLock<TunnelState>>,
        sender: Arc<RwLock<Option<mpsc::Sender<OutMsg>>>>,
        chrome_registrations: Arc<RwLock<HashMap<String, ChromeRegistration>>>,
        tcp_connections: Arc<RwLock<HashMap<String, TcpConnection>>>,
        manually_disconnected: Arc<RwLock<bool>>,
        reconnect_params: Arc<RwLock<Option<ReconnectParams>>>,
        shutdown: Arc<RwLock<Option<mpsc::Sender<()>>>>,
        generation: Arc<RwLock<u64>>,
        app_handle: Option<AppHandle>,
    ) {
        {
            let mut s = state.write();
            s.reconnecting = true;
            s.reconnect_attempts = 0;
        }

        let mut delay_ms: u64 = 1000;
        const MAX_DELAY_MS: u64 = 30000;

        loop {
            // Check termination conditions
            if *manually_disconnected.read() || *generation.read() != my_gen {
                tracing::info!("Reconnect loop stopping (manual disconnect or new generation)");
                break;
            }

            let params = match reconnect_params.read().clone() {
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

            if let Some(ref handle) = app_handle {
                let _ = handle.emit(
                    "tunnel-reconnecting",
                    serde_json::json!({
                        "attempts": attempts,
                        "nextRetryMs": delay_ms
                    }),
                );
            }

            tokio::time::sleep(Duration::from_millis(delay_ms)).await;

            if *manually_disconnected.read() || *generation.read() != my_gen {
                break;
            }

            // Clean up state
            *sender.write() = None;
            chrome_registrations.write().clear();
            tcp_connections.write().clear();

            match connect_async(&params.server_url).await {
                Ok((ws_stream, _)) => {
                    let (mut write, mut read) = ws_stream.split();

                    // Authenticate
                    let timestamp = current_timestamp();
                    let nonce = generate_nonce();
                    let signature = generate_hmac_signature(
                        &params.auth_key, &nonce, timestamp, &params.bridge_name,
                    );
                    let auth_bytes = protocol::encode(protocol::MSG_AUTH, &protocol::Auth {
                        key: signature,
                        bridge_name: params.bridge_name.clone(),
                        version: env!("CARGO_PKG_VERSION").to_string(),
                        timestamp,
                        nonce,
                        machine_id: get_machine_id(),
                    });

                    if write.send(WsMessage::Binary(auth_bytes.into())).await.is_err() {
                        delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                        continue;
                    }

                    // Wait for auth response
                    let auth_result: protocol::AuthResult = match tokio::time::timeout(
                        Duration::from_secs(10), read.next()
                    ).await {
                        Ok(Some(Ok(WsMessage::Binary(data)))) => {
                            match protocol::decode(&data) {
                                Some((protocol::MSG_AUTH_RESULT, payload)) => {
                                    match serde_json::from_slice(payload) {
                                        Ok(r) => r,
                                        Err(_) => { delay_ms = (delay_ms * 2).min(MAX_DELAY_MS); continue; }
                                    }
                                }
                                _ => { delay_ms = (delay_ms * 2).min(MAX_DELAY_MS); continue; }
                            }
                        }
                        _ => { delay_ms = (delay_ms * 2).min(MAX_DELAY_MS); continue; }
                    };

                    if !auth_result.success {
                        tracing::warn!("Auth failed during reconnect: {}", auth_result.error);
                        delay_ms = (delay_ms * 2).min(MAX_DELAY_MS);
                        continue;
                    }

                    {
                        let mut s = state.write();
                        s.connected = true;
                        s.reconnecting = false;
                        s.reconnect_attempts = 0;
                        s.next_retry_ms = 0;
                        s.bridge_id = Some(auth_result.bridge_id.clone());
                        s.server_url = Some(params.server_url.clone());
                    }
                    tracing::info!("Re-authenticated successfully, bridge_id: {}", auth_result.bridge_id);

                    // Create message channels
                    let (tx, rx) = mpsc::channel::<OutMsg>(100);
                    let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>(1);
                    *sender.write() = Some(tx.clone());
                    *shutdown.write() = Some(shutdown_tx);

                    // Re-register Chrome instances
                    if let Some(ref manager) = params.chrome_manager {
                        if let Some(ref config) = params.config {
                            let instances = config.read().chrome_instances.clone();
                            for instance in instances {
                                if manager.is_instance_running(&instance.id) {
                                    let chrome_id = generate_stable_chrome_id(&params.machine_uuid, &instance.user_data_dir);
                                    let reg_bytes = protocol::encode(protocol::MSG_REGISTER_CHROME, &protocol::RegisterChrome {
                                        chrome_id: chrome_id.clone(),
                                        host: "127.0.0.1".to_string(),
                                        port: instance.port as u32,
                                        user_data_dir: instance.user_data_dir.clone(),
                                    });
                                    if write.send(WsMessage::Binary(reg_bytes.into())).await.is_ok() {
                                        tracing::info!("Re-registered Chrome instance: {}", chrome_id);
                                        chrome_registrations.write().insert(
                                            chrome_id.clone(),
                                            ChromeRegistration {
                                                chrome_id,
                                                host: "127.0.0.1".to_string(),
                                                port: instance.port,
                                                user_data_dir: instance.user_data_dir.clone(),
                                                local_port: None,
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }

                    if let Some(ref handle) = app_handle {
                        let _ = handle.emit("tunnel-reconnected", serde_json::json!({}));
                    }

                    // Run unified message loop
                    let disconnect_reason = Self::run_message_loop(
                        &mut write, &mut read, rx, shutdown_rx,
                        &sender, &state, &chrome_registrations, &tcp_connections,
                    ).await;

                    // Disconnected again
                    {
                        let mut s = state.write();
                        s.connected = false;
                        s.bridge_id = None;
                    }
                    tcp_connections.write().clear();

                    if *manually_disconnected.read() || *generation.read() != my_gen {
                        return;
                    }

                    if let Some(ref handle) = app_handle {
                        let _ = handle.emit(
                            "tunnel-connection-lost",
                            serde_json::json!({
                                "error": disconnect_reason.unwrap_or_else(|| "Unknown".to_string())
                            }),
                        );
                    }

                    // Reset delay and continue reconnection loop
                    delay_ms = 1000;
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

    /// Register all running Chrome instances via WebSocket write half.
    async fn register_running_chromes(
        &self,
        params: &ReconnectParams,
        write: &mut futures_util::stream::SplitSink<
            tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
            WsMessage,
        >,
    ) {
        let Some(ref manager) = params.chrome_manager else { return };
        let Some(ref config) = params.config else { return };
        let instances = config.read().chrome_instances.clone();
        for instance in instances {
            if manager.is_instance_running(&instance.id) {
                let chrome_id = generate_stable_chrome_id(&params.machine_uuid, &instance.user_data_dir);
                let reg_bytes = protocol::encode(protocol::MSG_REGISTER_CHROME, &protocol::RegisterChrome {
                    chrome_id: chrome_id.clone(),
                    host: "127.0.0.1".to_string(),
                    port: instance.port as u32,
                    user_data_dir: instance.user_data_dir.clone(),
                });
                if write.send(WsMessage::Binary(reg_bytes.into())).await.is_ok() {
                    tracing::info!("Registered Chrome instance: {}", chrome_id);
                    self.chrome_registrations.write().insert(
                        chrome_id.clone(),
                        ChromeRegistration {
                            chrome_id,
                            host: "127.0.0.1".to_string(),
                            port: instance.port,
                            user_data_dir: instance.user_data_dir.clone(),
                            local_port: None,
                        },
                    );
                }
            }
        }
    }

    /// Handle incoming tunnel message
    async fn handle_message(
        data: &[u8],
        sender: &Arc<RwLock<Option<mpsc::Sender<OutMsg>>>>,
        state: &Arc<RwLock<TunnelState>>,
        chrome_registrations: &Arc<RwLock<HashMap<String, ChromeRegistration>>>,
        tcp_connections: &Arc<RwLock<HashMap<String, TcpConnection>>>,
    ) {
        let Some((msg_type, payload)) = protocol::decode(data) else {
            tracing::warn!("Failed to decode tunnel message");
            return;
        };

        match msg_type {
            protocol::MSG_HEARTBEAT_ACK => {
                if let Ok(ack) = serde_json::from_slice::<protocol::HeartbeatAck>(payload) {
                    let now = current_timestamp();
                    let mut state = state.write();
                    state.last_heartbeat = Some(now);
                    state.latency_ms = Some(now.saturating_sub(ack.timestamp));
                }
            }

            protocol::MSG_CHROME_REGISTERED => {
                if let Ok(msg) = serde_json::from_slice::<protocol::ChromeRegistered>(payload) {
                    if msg.success {
                        if let Some(reg) = chrome_registrations.write().get_mut(&msg.chrome_id) {
                            reg.local_port = Some(msg.local_port);
                        }
                        tracing::info!("Chrome registered: {} → server port {}", msg.chrome_id, msg.local_port);
                    } else {
                        tracing::error!("Failed to register Chrome {}: {}", msg.chrome_id, msg.error);
                    }
                }
            }

            protocol::MSG_CONNECT => {
                if let Ok(msg) = serde_json::from_slice::<protocol::Connect>(payload) {
                    let reg = chrome_registrations.read().get(&msg.chrome_id).cloned();
                    if let Some(reg) = reg {
                        let sender_clone = sender.clone();
                        let tcp_connections_clone = tcp_connections.clone();
                        let conn_id = msg.connection_id.clone();

                        tokio::spawn(async move {
                            match TcpStream::connect(format!("{}:{}", reg.host, reg.port)).await {
                                Ok(stream) => {
                                    // Send ConnectAck success
                                    Self::send_msg(&sender_clone, protocol::MSG_CONNECT_ACK, &protocol::ConnectAck {
                                        connection_id: conn_id.clone(),
                                        success: true,
                                        error: String::new(),
                                    }).await;

                                    Self::handle_tcp_connection(
                                        conn_id, stream, sender_clone, tcp_connections_clone,
                                    ).await;
                                }
                                Err(e) => {
                                    tracing::error!("Failed to connect to Chrome {}: {}", msg.chrome_id, e);
                                    Self::send_msg(&sender_clone, protocol::MSG_CONNECT_ACK, &protocol::ConnectAck {
                                        connection_id: conn_id,
                                        success: false,
                                        error: e.to_string(),
                                    }).await;
                                }
                            }
                        });
                    } else {
                        tracing::warn!("Connect request for unknown Chrome: {}", msg.chrome_id);
                        Self::send_msg(sender, protocol::MSG_CONNECT_ACK, &protocol::ConnectAck {
                            connection_id: msg.connection_id,
                            success: false,
                            error: "Chrome not registered".to_string(),
                        }).await;
                    }
                }
            }

            protocol::MSG_DATA => {
                if let Some((conn_id, raw)) = protocol::decode_data(payload) {
                    let tx = tcp_connections.read().get(conn_id).map(|c| c.tx.clone());
                    if let Some(tx) = tx {
                        let _ = tx.send(raw.to_vec()).await;
                    }
                }
            }

            protocol::MSG_CLOSE => {
                if let Ok(msg) = serde_json::from_slice::<protocol::Close>(payload) {
                    tcp_connections.write().remove(&msg.connection_id);
                    tracing::debug!("Connection {} closed by server: {}", msg.connection_id, msg.reason);
                }
            }

            protocol::MSG_STATE_SYNC_ACK => {
                if let Ok(msg) = serde_json::from_slice::<protocol::StateSyncAck>(payload) {
                    tracing::info!(
                        "StateSyncAck: success={}, server_version={}, missing={:?}, stale={:?}",
                        msg.success, msg.server_version, msg.missing_chrome_ids, msg.stale_chrome_ids
                    );
                    if msg.success {
                        state.write().state_version = msg.server_version;
                    }
                    // Re-register missing Chrome instances
                    if !msg.missing_chrome_ids.is_empty() {
                        // Collect registration data while holding the lock, then release before await
                        let to_register: Vec<protocol::RegisterChrome> = {
                            let regs = chrome_registrations.read();
                            msg.missing_chrome_ids.iter().filter_map(|chrome_id| {
                                regs.get(chrome_id).map(|reg| protocol::RegisterChrome {
                                    chrome_id: reg.chrome_id.clone(),
                                    host: reg.host.clone(),
                                    port: reg.port as u32,
                                    user_data_dir: reg.user_data_dir.clone(),
                                })
                            }).collect()
                        };
                        for reg_msg in &to_register {
                            Self::send_msg(sender, protocol::MSG_REGISTER_CHROME, reg_msg).await;
                            tracing::info!("Re-registering missing Chrome: {}", reg_msg.chrome_id);
                        }
                    }
                }
            }

            protocol::MSG_HEALTH_CHECK => {
                if let Ok(msg) = serde_json::from_slice::<protocol::HealthCheck>(payload) {
                    let sender_clone = sender.clone();
                    let chrome_registrations_clone = chrome_registrations.clone();
                    tokio::spawn(async move {
                        let result = Self::perform_health_check(
                            &msg.chrome_id, msg.check_connectivity, msg.timeout_ms,
                            &chrome_registrations_clone,
                        ).await;
                        Self::send_msg(&sender_clone, protocol::MSG_HEALTH_CHECK_RESULT, &result).await;
                    });
                }
            }

            _ => {
                tracing::debug!("Unhandled tunnel message type: 0x{:02x}", msg_type);
            }
        }
    }

    /// Helper: send a JSON-encoded message via the sender channel.
    async fn send_msg<T: serde::Serialize>(
        sender: &Arc<RwLock<Option<mpsc::Sender<OutMsg>>>>,
        msg_type: u8,
        payload: &T,
    ) {
        let tx = sender.read().clone();
        if let Some(tx) = tx {
            let bytes = protocol::encode(msg_type, payload);
            let _ = tx.send(OutMsg::Bytes(bytes)).await;
        }
    }

    /// Handle a TCP connection to Chrome
    async fn handle_tcp_connection(
        connection_id: String,
        stream: TcpStream,
        sender: Arc<RwLock<Option<mpsc::Sender<OutMsg>>>>,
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
                tx,
            },
        );

        let conn_id_read = connection_id.clone();
        let sender_read = sender.clone();
        let tcp_connections_read = tcp_connections.clone();

        // Spawn read task (Chrome → Server) with reusable buffer
        let read_task = tokio::spawn(async move {
            let mut buf = vec![0u8; 65536]; // 64KB reusable buffer
            loop {
                match read_half.read(&mut buf).await {
                    Ok(0) => break, // EOF
                    Ok(n) => {
                        // Binary-encode Data message (hot path — no JSON)
                        let data = protocol::encode_data(&conn_id_read, &buf[..n]);
                        let tx = sender_read.read().clone();
                        if let Some(tx) = tx {
                            if tx.send(OutMsg::Bytes(data)).await.is_err() {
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
                let close_bytes = protocol::encode(protocol::MSG_CLOSE, &protocol::Close {
                    connection_id: conn_id_read.clone(),
                    reason: protocol::CLOSE_REASON_NORMAL.to_string(),
                });
                let _ = tx.send(OutMsg::Bytes(close_bytes)).await;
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
        tracing::info!("Disconnecting tunnel client...");

        // Set manually_disconnected flag FIRST to prevent reconnection attempts
        *self.manually_disconnected.write() = true;

        // Send shutdown signal to stop the message loop
        let shutdown_tx = self.shutdown.write().take();
        if let Some(tx) = shutdown_tx {
            tracing::debug!("Sending shutdown signal to message loop");
            let _ = tx.send(()).await;
        }

        // Give the async task time to receive the shutdown signal and clean up
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // Clear all resources
        *self.sender.write() = None;
        self.chrome_registrations.write().clear();
        self.tcp_connections.write().clear();

        // Clear reconnect params to prevent any stale reconnection
        *self.reconnect_params.write() = None;

        // Reset all state
        {
            let mut state = self.state.write();
            state.connected = false;
            state.reconnecting = false;
            state.reconnect_attempts = 0;
            state.next_retry_ms = 0;
            state.bridge_id = None;
            state.server_url = None;
            state.last_heartbeat = None;
            state.latency_ms = None;
        }

        tracing::info!("Tunnel client disconnected and cleaned up");
        Ok(())
    }

    /// Get current tunnel state
    pub fn get_state(&self) -> TunnelState {
        self.state.read().clone()
    }

    /// Get the current bridge ID (if connected)
    pub fn get_bridge_id(&self) -> Option<String> {
        self.state.read().bridge_id.clone()
    }

    /// Register a Chrome instance with the tunnel server
    pub async fn register_chrome(&self, chrome_id: &str, host: &str, port: u16, user_data_dir: &str) -> Result<()> {
        let sender = self.sender.read().clone();
        if let Some(tx) = sender {
            let bytes = protocol::encode(protocol::MSG_REGISTER_CHROME, &protocol::RegisterChrome {
                chrome_id: chrome_id.to_string(),
                host: host.to_string(),
                port: port as u32,
                user_data_dir: user_data_dir.to_string(),
            });
            tx.send(OutMsg::Bytes(bytes))
                .await
                .map_err(|_| AppError::TunnelConnectionFailed("Channel closed".to_string()))?;

            self.chrome_registrations.write().insert(
                chrome_id.to_string(),
                ChromeRegistration {
                    chrome_id: chrome_id.to_string(),
                    host: host.to_string(),
                    port,
                    user_data_dir: user_data_dir.to_string(),
                    local_port: None,
                },
            );
            Ok(())
        } else {
            Err(AppError::TunnelNotConnected)
        }
    }

    /// Perform health check on a Chrome instance
    async fn perform_health_check(
        chrome_id: &str,
        check_connectivity: bool,
        timeout_ms: u32,
        chrome_registrations: &Arc<RwLock<HashMap<String, ChromeRegistration>>>,
    ) -> protocol::HealthCheckResult {
        let reg = chrome_registrations.read().get(chrome_id).cloned();

        let Some(reg) = reg else {
            return protocol::HealthCheckResult {
                chrome_id: chrome_id.to_string(),
                healthy: false,
                latency_ms: 0,
                error: "Chrome not registered".to_string(),
            };
        };

        if !check_connectivity {
            return protocol::HealthCheckResult {
                chrome_id: chrome_id.to_string(),
                healthy: true,
                latency_ms: 0,
                error: String::new(),
            };
        }

        let start = std::time::Instant::now();
        let addr = format!("{}:{}", reg.host, reg.port);
        let timeout = Duration::from_millis(timeout_ms as u64);

        match tokio::time::timeout(timeout, TcpStream::connect(&addr)).await {
            Ok(Ok(_stream)) => {
                let latency = start.elapsed().as_millis() as u32;
                protocol::HealthCheckResult {
                    chrome_id: chrome_id.to_string(),
                    healthy: true,
                    latency_ms: latency,
                    error: String::new(),
                }
            }
            Ok(Err(e)) => protocol::HealthCheckResult {
                chrome_id: chrome_id.to_string(),
                healthy: false,
                latency_ms: 0,
                error: format!("Connection failed: {}", e),
            },
            Err(_) => protocol::HealthCheckResult {
                chrome_id: chrome_id.to_string(),
                healthy: false,
                latency_ms: 0,
                error: format!("Connection timeout ({}ms)", timeout_ms),
            },
        }
    }

    /// Unregister a Chrome instance from the tunnel server
    pub async fn unregister_chrome(&self, chrome_id: &str) -> Result<()> {
        let sender = self.sender.read().clone();
        if let Some(tx) = sender {
            let bytes = protocol::encode(protocol::MSG_UNREGISTER_CHROME, &protocol::UnregisterChrome {
                chrome_id: chrome_id.to_string(),
            });
            tx.send(OutMsg::Bytes(bytes))
                .await
                .map_err(|_| AppError::TunnelConnectionFailed("Channel closed".to_string()))?;

            self.chrome_registrations.write().remove(chrome_id);
            tracing::info!("Unregistered Chrome instance: {}", chrome_id);
            Ok(())
        } else {
            self.chrome_registrations.write().remove(chrome_id);
            Ok(())
        }
    }
}

/// Get machine identifier for display purposes
fn get_machine_id() -> String {
    match mac_address::get_mac_address() {
        Ok(Some(mac)) => mac.to_string(),
        _ => hostname::get()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|_| "unknown".to_string()),
    }
}

/// Normalize a file path for stable hashing
fn normalize_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    normalized.trim_end_matches('/').to_string()
}

/// Generate a stable chrome_id (public API)
pub fn generate_stable_chrome_id_pub(machine_uuid: &str, user_data_dir: &str) -> String {
    generate_stable_chrome_id(machine_uuid, user_data_dir)
}

/// Generate a stable chrome_id based on persisted machine UUID and user_data_dir
fn generate_stable_chrome_id(machine_uuid: &str, user_data_dir: &str) -> String {
    use sha2::{Sha256, Digest};
    let normalized = normalize_path(user_data_dir);
    let input = format!("{}:{}", machine_uuid, normalized);
    let hash = Sha256::digest(input.as_bytes());
    let hex_str = hex::encode(hash);
    format!("chr-{}", &hex_str[..16])
}

fn current_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn generate_nonce() -> String {
    use rand::Rng;
    let mut rng = rand::rng();
    let bytes: [u8; 16] = rng.random();
    hex::encode(bytes)
}

fn generate_hmac_signature(key: &str, nonce: &str, timestamp: u64, bridge_name: &str) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    type HmacSha256 = Hmac<Sha256>;

    let message = format!("{}:{}:{}", nonce, timestamp, bridge_name);
    let mut mac = HmacSha256::new_from_slice(key.as_bytes())
        .expect("HMAC can take key of any size");
    mac.update(message.as_bytes());
    hex::encode(mac.finalize().into_bytes())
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
    pub state_version: u64,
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
            state_version: state.state_version,
        }
    }
}
