use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, Runtime,
};

use crate::state::AppState;

pub fn setup_tray<R: Runtime>(app: &tauri::App<R>) -> Result<(), Box<dyn std::error::Error>> {
    let toggle = MenuItem::with_id(app, "toggle", "显示/隐藏", true, None::<&str>)?;
    let start_chrome = MenuItem::with_id(app, "start_chrome", "启动 Chrome", true, None::<&str>)?;
    let stop_chrome = MenuItem::with_id(app, "stop_chrome", "停止 Chrome", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&toggle, &start_chrome, &stop_chrome, &quit])?;

    let _tray = TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => {
                if let Some(window) = app.get_webview_window("main") {
                    if window.is_visible().unwrap_or(false) {
                        let _ = window.hide();
                    } else {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
            }
            "start_chrome" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    // 获取活动实例并启动
                    let instance = {
                        let config = state.config.read();
                        config.get_active_instance().cloned()
                    };
                    if let Some(inst) = instance {
                        if let Err(e) = state.chrome_manager.start_instance(&inst).await {
                            tracing::error!("Failed to start Chrome: {}", e);
                        }
                    } else {
                        tracing::warn!("No active instance to start");
                    }
                });
            }
            "stop_chrome" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    // 获取活动实例ID并停止
                    let instance_id = {
                        let config = state.config.read();
                        config.active_instance_id.clone()
                    };
                    if let Some(id) = instance_id {
                        if let Err(e) = state.chrome_manager.stop_instance(&id).await {
                            tracing::error!("Failed to stop Chrome: {}", e);
                        }
                    }
                });
            }
            "quit" => {
                // Stop all Chrome instances before quitting
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<AppState>();
                    let _ = state.chrome_manager.stop_all().await;
                    let _ = state.tunnel_client.disconnect().await;
                    app_handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        })
        .build(app)?;

    Ok(())
}
