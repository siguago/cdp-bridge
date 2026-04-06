use tauri::{AppHandle, State};

use crate::chrome::InstanceStatus;
use crate::config::{AppConfig, ChromeInstance};
use crate::error::{AppError, Result};
use crate::state::AppState;
use crate::tunnel::TunnelStatus;

// ============================================================================
// Chrome 实例管理命令
// ============================================================================

/// 获取所有 Chrome 实例列表
#[tauri::command]
pub async fn get_chrome_instances(state: State<'_, AppState>) -> Result<Vec<ChromeInstance>> {
    let db = state.database.lock();
    db.get_all_instances()
}

/// 获取所有实例的状态
#[tauri::command]
pub async fn get_all_instance_status(state: State<'_, AppState>) -> Result<Vec<InstanceStatus>> {
    let instances = {
        let db = state.database.lock();
        db.get_all_instances()?
    };

    let mut statuses = Vec::new();
    for instance in &instances {
        let status = state.chrome_manager.get_instance_status(instance).await;
        statuses.push(status);
    }

    Ok(statuses)
}

/// 创建新的 Chrome 实例
#[tauri::command]
pub async fn create_chrome_instance(
    state: State<'_, AppState>,
    name: String,
    port: u16,
    user_data_dir: Option<String>,
    auto_start: Option<bool>,
) -> Result<ChromeInstance> {
    tracing::info!("Creating Chrome instance: {} on port {}", name, port);

    let instance = ChromeInstance::new(name, port, user_data_dir, auto_start.unwrap_or(false));
    let instance_clone = instance.clone();

    {
        let db = state.database.lock();
        db.insert_instance(&instance)?;
    }

    // 同步更新内存中的配置
    state.reload_config();

    Ok(instance_clone)
}

/// 删除 Chrome 实例
#[tauri::command]
pub async fn delete_chrome_instance(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<bool> {
    tracing::info!("Deleting Chrome instance: {}", instance_id);

    // 先停止实例（如果正在运行）
    state.chrome_manager.stop_instance(&instance_id).await?;

    let removed = {
        let db = state.database.lock();
        db.delete_instance(&instance_id)?
    };

    if removed {
        // 同步更新内存中的配置
        state.reload_config();
    }

    Ok(removed)
}

/// 更新 Chrome 实例
#[tauri::command]
pub async fn update_chrome_instance(
    state: State<'_, AppState>,
    instance_id: String,
    name: String,
    port: u16,
    auto_start: Option<bool>,
) -> Result<bool> {
    tracing::info!("Updating Chrome instance: {} -> {} on port {}", instance_id, name, port);

    let updated = {
        let db = state.database.lock();
        db.update_instance(&instance_id, &name, port, auto_start.unwrap_or(false))?
    };

    if updated {
        // 同步更新内存中的配置
        state.reload_config();
    }

    Ok(updated)
}

/// 切换自动启动状态
#[tauri::command]
pub async fn toggle_auto_start(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<bool> {
    tracing::info!("Toggling auto_start for instance: {}", instance_id);

    let toggled = {
        let db = state.database.lock();
        db.toggle_auto_start(&instance_id)?
    };

    if toggled {
        // 同步更新内存中的配置
        state.reload_config();
    }

    Ok(toggled)
}

/// 获取所有自动启动的实例
#[tauri::command]
pub async fn get_auto_start_instances(state: State<'_, AppState>) -> Result<Vec<ChromeInstance>> {
    let db = state.database.lock();
    db.get_auto_start_instances()
}

/// 启动指定的 Chrome 实例
#[tauri::command]
pub async fn start_chrome_instance(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<()> {
    tracing::info!("IPC: start_chrome_instance {}", instance_id);

    let instance = {
        let db = state.database.lock();
        db.get_instance(&instance_id)?
    };

    match instance {
        Some(inst) => {
            // Start the Chrome instance
            state.chrome_manager.start_instance(&inst).await?;

            // If tunnel is connected, register the Chrome instance
            if state.tunnel_client.get_bridge_id().is_some() {
                let chrome_id = crate::tunnel::client::generate_stable_chrome_id_pub(&state.machine_uuid, &inst.user_data_dir);
                if let Err(e) = state
                    .tunnel_client
                    .register_chrome(&chrome_id, "127.0.0.1", inst.port, &inst.user_data_dir)
                    .await
                {
                    // Registration failure should not fail the start operation
                    tracing::warn!(
                        "Failed to register Chrome instance {} with tunnel: {}",
                        chrome_id,
                        e
                    );
                } else {
                    tracing::info!("Registered Chrome instance {} with tunnel", chrome_id);
                }
            }

            Ok(())
        }
        None => Err(AppError::ChromeStartFailed(format!(
            "Instance not found: {}",
            instance_id
        ))),
    }
}

/// 停止指定的 Chrome 实例
#[tauri::command]
pub async fn stop_chrome_instance(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<()> {
    tracing::info!("IPC: stop_chrome_instance {}", instance_id);

    // Get instance info for unregistration (need port for chrome_id)
    let instance = {
        let db = state.database.lock();
        db.get_instance(&instance_id)?
    };

    // If tunnel is connected and instance exists, unregister the Chrome first
    if let Some(ref inst) = instance {
        if state.tunnel_client.get_bridge_id().is_some() {
            let chrome_id = crate::tunnel::client::generate_stable_chrome_id_pub(&state.machine_uuid, &inst.user_data_dir);
            if let Err(e) = state.tunnel_client.unregister_chrome(&chrome_id).await {
                // Unregistration failure should not fail the stop operation
                tracing::warn!(
                    "Failed to unregister Chrome instance {} from tunnel: {}",
                    chrome_id,
                    e
                );
            } else {
                tracing::info!("Unregistered Chrome instance {} from tunnel", chrome_id);
            }
        }
    }

    // Stop the Chrome instance
    state.chrome_manager.stop_instance(&instance_id).await
}

/// 获取指定实例的状态
#[tauri::command]
pub async fn get_instance_status(
    state: State<'_, AppState>,
    instance_id: String,
) -> Result<InstanceStatus> {
    let instance = {
        let db = state.database.lock();
        db.get_instance(&instance_id)?
    };

    match instance {
        Some(inst) => Ok(state.chrome_manager.get_instance_status(&inst).await),
        None => Err(AppError::ChromeStartFailed(format!(
            "Instance not found: {}",
            instance_id
        ))),
    }
}

// ============================================================================
// 隧道命令
// ============================================================================

/// 连接到隧道服务器
#[tauri::command]
pub async fn connect_tunnel(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    server_url: String,
    auth_key: String,
) -> Result<()> {
    tracing::info!("IPC: connect_tunnel to {}", server_url);

    let client_name = {
        let config = state.config.read();
        config.client_name.clone()
    };

    state
        .tunnel_client
        .connect(
            &server_url,
            &auth_key,
            &client_name,
            &state.machine_uuid,
            Some(app_handle),
            Some(state.chrome_manager.clone()),
            Some(state.config.clone()),
        )
        .await
}

/// 断开隧道连接
#[tauri::command]
pub async fn disconnect_tunnel(state: State<'_, AppState>) -> Result<()> {
    tracing::info!("IPC: disconnect_tunnel");
    state.tunnel_client.disconnect().await
}

/// 获取隧道状态
#[tauri::command]
pub async fn get_tunnel_status(state: State<'_, AppState>) -> Result<TunnelStatus> {
    let tunnel_state = state.tunnel_client.get_state();
    Ok(TunnelStatus::from(tunnel_state))
}


/// 测试隧道连接结果
#[derive(serde::Serialize)]
pub struct TestConnectionResult {
    pub success: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

/// 测试隧道服务器连接（不实际连接，只验证可达性）
#[tauri::command]
pub async fn test_tunnel_connection(
    server_url: String,
    auth_key: String,
) -> Result<TestConnectionResult> {
    use std::time::Instant;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    tracing::info!("IPC: test_tunnel_connection to {}", server_url);

    let start = Instant::now();

    // 构建 WebSocket 请求
    let mut request = match server_url.into_client_request() {
        Ok(r) => r,
        Err(e) => {
            return Ok(TestConnectionResult {
                success: false,
                latency_ms: None,
                error: Some(format!("Invalid URL: {}", e)),
            });
        }
    };

    // 添加认证头
    let header_value = match format!("Bearer {}", auth_key).parse() {
        Ok(v) => v,
        Err(_) => {
            return Ok(TestConnectionResult {
                success: false,
                latency_ms: None,
                error: Some("Invalid auth key for HTTP header".to_string()),
            });
        }
    };
    request.headers_mut().insert("Authorization", header_value);

    // 尝试连接（5秒超时）
    let connect_result = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio_tungstenite::connect_async(request),
    )
    .await;

    match connect_result {
        Ok(Ok((ws_stream, _))) => {
            let latency = start.elapsed().as_millis() as u64;

            // 立即关闭连接
            drop(ws_stream);

            Ok(TestConnectionResult {
                success: true,
                latency_ms: Some(latency),
                error: None,
            })
        }
        Ok(Err(e)) => Ok(TestConnectionResult {
            success: false,
            latency_ms: None,
            error: Some(format!("Connection failed: {}", e)),
        }),
        Err(_) => Ok(TestConnectionResult {
            success: false,
            latency_ms: None,
            error: Some("Connection timeout (5s)".to_string()),
        }),
    }
}

// ============================================================================
// 配置命令
// ============================================================================

/// 获取应用配置
#[tauri::command]
pub async fn get_config(state: State<'_, AppState>) -> Result<AppConfig> {
    // 重新从数据库加载以确保最新
    state.reload_config();
    let config = state.config.read().clone();
    Ok(config)
}

/// 保存应用配置
#[tauri::command]
pub async fn save_config(state: State<'_, AppState>, config: AppConfig) -> Result<()> {
    tracing::info!("IPC: save_config");

    // 同步到数据库
    state.sync_config_to_db(&config)?;

    // 更新内存中的配置
    *state.config.write() = config;

    Ok(())
}

// ============================================================================
// 工具命令
// ============================================================================

/// 获取 Chrome 实例的默认基础目录
#[tauri::command]
pub fn get_chrome_profiles_base_dir() -> String {
    crate::config::chrome_instances_base_dir()
        .to_string_lossy()
        .to_string()
}

// ============================================================================
// 开机自启动命令
// ============================================================================

/// 获取开机自启动状态
#[tauri::command]
pub async fn get_app_autostart(app_handle: AppHandle) -> Result<bool> {
    use tauri_plugin_autostart::ManagerExt;

    let autostart_manager = app_handle.autolaunch();
    autostart_manager
        .is_enabled()
        .map_err(|e| AppError::ConfigError(format!("Failed to get autostart status: {}", e)))
}

/// 设置开机自启动
#[tauri::command]
pub async fn set_app_autostart(app_handle: AppHandle, enabled: bool) -> Result<()> {
    use tauri_plugin_autostart::ManagerExt;

    tracing::info!("Setting app autostart to: {}", enabled);

    let autostart_manager = app_handle.autolaunch();
    if enabled {
        autostart_manager
            .enable()
            .map_err(|e| AppError::ConfigError(format!("Failed to enable autostart: {}", e)))?;
    } else {
        autostart_manager
            .disable()
            .map_err(|e| AppError::ConfigError(format!("Failed to disable autostart: {}", e)))?;
    }

    Ok(())
}

// ============================================================================
// 日志命令
// ============================================================================

/// 获取日志文件夹路径
#[tauri::command]
pub fn get_logs_dir() -> String {
    crate::logging::get_log_dir().to_string_lossy().to_string()
}

/// 打开日志文件夹
#[tauri::command]
pub async fn open_logs_folder(app_handle: AppHandle) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;

    let log_dir = crate::logging::get_log_dir();

    // Ensure log directory exists
    if let Err(e) = std::fs::create_dir_all(&log_dir) {
        return Err(AppError::ConfigError(format!(
            "Failed to create logs directory: {}",
            e
        )));
    }

    // Open with system file manager
    app_handle
        .opener()
        .reveal_item_in_dir(&log_dir)
        .map_err(|e| AppError::ConfigError(format!("Failed to open logs folder: {}", e)))
}
