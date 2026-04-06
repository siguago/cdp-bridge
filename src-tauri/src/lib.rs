mod chrome;
mod cdp;
mod protocol;
mod tunnel;
mod commands;
mod config;
mod database;
mod error;
mod logging;
mod state;
mod tray;

use state::AppState;
use std::time::Duration;
use tauri::{Emitter, Manager};
#[cfg(target_os = "windows")]
use tauri::image::Image;
use tauri_plugin_autostart::MacosLauncher;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Initialize logging with file output
    // Keep the guard alive for the entire application lifetime
    let _log_guard = logging::init_logging();

    tracing::info!("Starting CDP Bridge...");

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(|app| {
            // Initialize app state - manage directly without Arc wrapper
            // Tauri handles thread-safety internally
            let state = AppState::new();
            app.manage(state);

            // Setup system tray
            tray::setup_tray(app)?;

            // Set window icon (use ICO on Windows for crisp taskbar icon)
            #[cfg(target_os = "windows")]
            if let Some(window) = app.get_webview_window("main") {
                let icon = Image::from_bytes(include_bytes!("../icons/icon.ico"))?;
                window.set_icon(icon)?;
            }

            // Auto-start instances marked with auto_start flag
            // Get the state from Tauri's managed state for async task
            let app_handle = app.handle().clone();
            let app_handle_for_monitor = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                auto_start_instances(app_handle).await;
            });

            // Start Chrome process monitor for auto-restart on crash
            tauri::async_runtime::spawn(async move {
                chrome_process_monitor(app_handle_for_monitor).await;
            });

            // Auto-connect tunnel if enabled
            let app_handle_for_tunnel = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                auto_connect_tunnel(app_handle_for_tunnel).await;
            });

            tracing::info!("CDP Bridge initialized successfully");
            Ok(())
        })
        // Handle window close events
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app_handle = window.app_handle().clone();
                let state = app_handle.state::<AppState>();

                // Check if minimize_to_tray is enabled
                let minimize_to_tray = {
                    let config = state.config.read();
                    config.minimize_to_tray
                };

                if minimize_to_tray {
                    // Hide window instead of closing
                    api.prevent_close();
                    let _ = window.hide();
                    tracing::info!("Window hidden to system tray");
                } else {
                    // Actually close: perform cleanup first
                    api.prevent_close();

                    tauri::async_runtime::spawn(async move {
                        tracing::info!("Window close requested, performing cleanup...");

                        let state = app_handle.state::<AppState>();

                        // Disconnect tunnel first
                        if let Err(e) = state.tunnel_client.disconnect().await {
                            tracing::warn!("Failed to disconnect tunnel on close: {}", e);
                        } else {
                            tracing::info!("Tunnel disconnected on close");
                        }

                        // Stop all Chrome instances
                        if let Err(e) = state.chrome_manager.stop_all().await {
                            tracing::warn!("Failed to stop Chrome instances on close: {}", e);
                        } else {
                            tracing::info!("Chrome instances stopped on close");
                        }

                        // Now actually exit
                        tracing::info!("Cleanup complete, exiting application");
                        app_handle.exit(0);
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            // Chrome 实例管理
            commands::get_chrome_instances,
            commands::get_all_instance_status,
            commands::create_chrome_instance,
            commands::delete_chrome_instance,
            commands::update_chrome_instance,
            commands::start_chrome_instance,
            commands::stop_chrome_instance,
            commands::get_instance_status,
            // 自动启动相关
            commands::toggle_auto_start,
            commands::get_auto_start_instances,
            // 隧道命令
            commands::connect_tunnel,
            commands::disconnect_tunnel,
            commands::get_tunnel_status,
            commands::test_tunnel_connection,
            // 配置命令
            commands::get_config,
            commands::save_config,
            // 工具命令
            commands::get_chrome_profiles_base_dir,
            // 开机自启动命令
            commands::get_app_autostart,
            commands::set_app_autostart,
            // 日志命令
            commands::get_logs_dir,
            commands::open_logs_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// 自动启动标记为 auto_start 的实例
async fn auto_start_instances(app_handle: tauri::AppHandle) {
    let state = app_handle.state::<AppState>();

    let instances = {
        let db = state.database.lock();
        match db.get_auto_start_instances() {
            Ok(instances) => instances,
            Err(e) => {
                tracing::error!("Failed to get auto-start instances: {}", e);
                return;
            }
        }
    };

    if instances.is_empty() {
        tracing::info!("No auto-start instances configured");
        return;
    }

    tracing::info!("Auto-starting {} instance(s)...", instances.len());

    for instance in instances {
        tracing::info!("Auto-starting instance: {} (port {})", instance.name, instance.port);
        if let Err(e) = state.chrome_manager.start_instance(&instance).await {
            tracing::error!("Failed to auto-start instance {}: {}", instance.name, e);
        } else {
            tracing::info!("Successfully auto-started instance: {}", instance.name);
        }
    }
}

/// Chrome 进程监控任务 - 每 5 秒检查一次崩溃的实例并自动重启
async fn chrome_process_monitor(app_handle: tauri::AppHandle) {
    // Wait a bit before starting monitor to let initial startup complete
    tokio::time::sleep(Duration::from_secs(10)).await;

    tracing::info!("Chrome process monitor started");

    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;

        let state = app_handle.state::<AppState>();

        // 1. Check for crashed instances
        let crashed_ids = state.chrome_manager.check_and_remove_crashed();

        if crashed_ids.is_empty() {
            continue;
        }

        tracing::info!("Detected {} crashed Chrome instance(s)", crashed_ids.len());

        // 2. Get instances that need auto-restart (auto_start = true)
        let instances_to_restart = {
            let db = state.database.lock();
            crashed_ids
                .iter()
                .filter_map(|id| db.get_instance(id).ok().flatten())
                .filter(|inst| inst.auto_start)
                .collect::<Vec<_>>()
        };

        // 3. Restart those instances
        for instance in instances_to_restart {
            tracing::info!(
                "Auto-restarting crashed instance: {} (port {})",
                instance.name,
                instance.port
            );
            if let Err(e) = state.chrome_manager.start_instance(&instance).await {
                tracing::error!(
                    "Failed to auto-restart instance {}: {}",
                    instance.name,
                    e
                );
            } else {
                tracing::info!(
                    "Successfully auto-restarted instance: {}",
                    instance.name
                );

                // If tunnel is connected, register the restarted Chrome instance
                if state.tunnel_client.get_bridge_id().is_some() {
                    let chrome_id = tunnel::client::generate_stable_chrome_id_pub(&state.machine_uuid, &instance.user_data_dir);
                    if let Err(e) = state
                        .tunnel_client
                        .register_chrome(&chrome_id, "127.0.0.1", instance.port, &instance.user_data_dir)
                        .await
                    {
                        tracing::warn!(
                            "Failed to register restarted Chrome instance {} with tunnel: {}",
                            chrome_id,
                            e
                        );
                    } else {
                        tracing::info!(
                            "Registered restarted Chrome instance {} with tunnel",
                            chrome_id
                        );
                    }
                }
            }
        }

        // 4. Emit event to notify frontend to refresh status
        let _ = app_handle.emit("chrome-status-changed", ());
    }
}

/// 自动连接隧道
async fn auto_connect_tunnel(app_handle: tauri::AppHandle) {
    // Wait a bit to ensure everything is ready
    tokio::time::sleep(Duration::from_secs(2)).await;

    let state = app_handle.state::<AppState>();

    let (server_url, auth_key, client_name, auto_connect) = {
        let config = state.config.read();
        (
            config.server_url.clone(),
            config.auth_key.clone(),
            config.client_name.clone(),
            config.auto_connect,
        )
    };

    if !auto_connect {
        tracing::info!("Auto-connect disabled");
        return;
    }

    if server_url.is_empty() {
        tracing::warn!("Auto-connect enabled but server URL is empty");
        return;
    }

    tracing::info!("Auto-connecting to tunnel server: {}", server_url);

    if let Err(e) = state
        .tunnel_client
        .connect(
            &server_url,
            &auth_key,
            &client_name,
            &state.machine_uuid,
            Some(app_handle.clone()),
            Some(state.chrome_manager.clone()),
            Some(state.config.clone()),
        )
        .await
    {
        tracing::error!("Failed to auto-connect tunnel: {}", e);
    } else {
        tracing::info!("Auto-connect initiated successfully");
    }
}
