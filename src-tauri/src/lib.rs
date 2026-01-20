mod chrome;
mod cdp;
mod tunnel;
mod commands;
mod config;
mod database;
mod error;
mod state;
mod tray;

use state::AppState;
use tauri::Manager;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Initialize logging
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "cdp_bridge=debug,info".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!("Starting CDP Bridge...");

    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // Initialize app state - manage directly without Arc wrapper
            // Tauri handles thread-safety internally
            let state = AppState::new();
            app.manage(state);

            // Setup system tray
            tray::setup_tray(app)?;

            // Auto-start instances marked with auto_start flag
            // Get the state from Tauri's managed state for async task
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                auto_start_instances(app_handle).await;
            });

            tracing::info!("CDP Bridge initialized successfully");
            Ok(())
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
            commands::set_active_instance,
            // 自动启动相关
            commands::toggle_auto_start,
            commands::get_auto_start_instances,
            // 旧的兼容命令（操作活动实例）
            commands::start_chrome,
            commands::stop_chrome,
            commands::get_chrome_status,
            // 隧道命令
            commands::connect_tunnel,
            commands::disconnect_tunnel,
            commands::get_tunnel_status,
            commands::get_tunnel_sessions,
            commands::test_tunnel_connection,
            // 配置命令
            commands::get_config,
            commands::save_config,
            // 工具命令
            commands::get_chrome_profiles_base_dir,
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
