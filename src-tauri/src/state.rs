use parking_lot::{Mutex, RwLock};
use std::sync::Arc;

use crate::chrome::ChromeManager;
use crate::config::{AppConfig, ChromeInstance};
use crate::database::Database;
use crate::tunnel::TunnelClient;

pub struct AppState {
    pub chrome_manager: Arc<ChromeManager>,
    pub tunnel_client: Arc<TunnelClient>,
    pub config: Arc<RwLock<AppConfig>>,
    pub database: Arc<Mutex<Database>>,
}

impl AppState {
    pub fn new() -> Self {
        // 初始化数据库
        let database = Database::new().expect("Failed to initialize database");

        // 尝试从 JSON 配置迁移
        let old_config_path = dirs::config_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("cdp-bridge")
            .join("config.json");
        if let Err(e) = database.migrate_from_json(&old_config_path) {
            tracing::warn!("Failed to migrate from JSON config: {}", e);
        }

        // 如果数据库没有实例，创建默认实例
        if !database.has_instances().unwrap_or(false) {
            let default_instance = ChromeInstance::default_instance();
            if let Err(e) = database.insert_instance(&default_instance) {
                tracing::error!("Failed to create default instance: {}", e);
            }
            // 设置默认活动实例
            if let Err(e) = database.set_config_value("active_instance_id", &default_instance.id) {
                tracing::error!("Failed to set default active instance: {}", e);
            }
        }

        // 加载配置（主要用于服务器 URL、auth key 等非实例设置）
        let config = Self::load_config_from_db(&database);

        Self {
            chrome_manager: Arc::new(ChromeManager::new()),
            tunnel_client: Arc::new(TunnelClient::new()),
            config: Arc::new(RwLock::new(config)),
            database: Arc::new(Mutex::new(database)),
        }
    }

    /// 从数据库加载配置
    fn load_config_from_db(database: &Database) -> AppConfig {
        let server_url = database.get_config_value("server_url")
            .ok().flatten()
            .unwrap_or_default();
        let auth_key = database.get_config_value("auth_key")
            .ok().flatten()
            .unwrap_or_default();
        let client_name = database.get_config_value("client_name")
            .ok().flatten()
            .unwrap_or_else(|| get_device_name());
        let auto_start_chrome = database.get_config_value("auto_start_chrome")
            .ok().flatten()
            .map(|s| s == "true")
            .unwrap_or(false);
        let auto_connect = database.get_config_value("auto_connect")
            .ok().flatten()
            .map(|s| s == "true")
            .unwrap_or(false);
        let minimize_to_tray = database.get_config_value("minimize_to_tray")
            .ok().flatten()
            .map(|s| s == "true")
            .unwrap_or(true);
        let start_minimized = database.get_config_value("start_minimized")
            .ok().flatten()
            .map(|s| s == "true")
            .unwrap_or(false);
        let active_instance_id = database.get_config_value("active_instance_id")
            .ok().flatten();

        // 从数据库加载实例列表
        let chrome_instances = database.get_all_instances()
            .unwrap_or_default();

        AppConfig {
            server_url,
            auth_key,
            client_name,
            auto_start_chrome,
            auto_connect,
            minimize_to_tray,
            start_minimized,
            chrome_instances,
            active_instance_id,
        }
    }

    /// 同步配置到数据库
    pub fn sync_config_to_db(&self, config: &AppConfig) -> crate::error::Result<()> {
        let db = self.database.lock();
        db.set_config_value("server_url", &config.server_url)?;
        db.set_config_value("auth_key", &config.auth_key)?;
        db.set_config_value("client_name", &config.client_name)?;
        db.set_config_value("auto_start_chrome", &config.auto_start_chrome.to_string())?;
        db.set_config_value("auto_connect", &config.auto_connect.to_string())?;
        db.set_config_value("minimize_to_tray", &config.minimize_to_tray.to_string())?;
        db.set_config_value("start_minimized", &config.start_minimized.to_string())?;
        if let Some(id) = &config.active_instance_id {
            db.set_config_value("active_instance_id", id)?;
        } else {
            db.delete_config_value("active_instance_id")?;
        }
        Ok(())
    }

    /// 重新加载配置（从数据库）
    pub fn reload_config(&self) {
        let db = self.database.lock();
        let config = Self::load_config_from_db(&db);
        *self.config.write() = config;
    }
}

/// 获取设备名称
fn get_device_name() -> String {
    hostname::get()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|_| "Unknown".to_string())
}
