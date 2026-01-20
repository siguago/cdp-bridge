use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

use crate::error::Result;

/// Chrome 实例配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeInstance {
    /// 实例唯一标识
    pub id: String,
    /// 实例名称（用户可读）
    pub name: String,
    /// CDP 调试端口
    pub port: u16,
    /// 用户数据目录
    pub user_data_dir: String,
    /// 是否为默认实例
    pub is_default: bool,
    /// 应用启动时自动开启
    pub auto_start: bool,
    /// 创建时间戳（Unix ms）
    pub created_at: u64,
    /// 更新时间戳（Unix ms）
    pub updated_at: u64,
}

impl ChromeInstance {
    /// 创建新实例
    pub fn new(name: String, port: u16, user_data_dir: Option<String>, auto_start: bool) -> Self {
        let id = Uuid::new_v4().to_string();
        let user_data_dir = user_data_dir.unwrap_or_else(|| {
            // 生成随机目录名
            let random_id = Uuid::new_v4().to_string()[..8].to_string();
            let base_dir = chrome_instances_base_dir();
            base_dir.join(&random_id).to_string_lossy().to_string()
        });
        let now = current_timestamp();

        Self {
            id,
            name,
            port,
            user_data_dir,
            is_default: false,
            auto_start,
            created_at: now,
            updated_at: now,
        }
    }

    /// 创建默认实例
    pub fn default_instance() -> Self {
        let random_id = Uuid::new_v4().to_string()[..8].to_string();
        let base_dir = chrome_instances_base_dir();
        let now = current_timestamp();

        Self {
            id: "default".to_string(),
            name: "默认实例".to_string(),
            port: 9222,
            user_data_dir: base_dir.join(&random_id).to_string_lossy().to_string(),
            is_default: true,
            auto_start: false,
            created_at: now,
            updated_at: now,
        }
    }

    /// 获取用户数据目录的 PathBuf
    pub fn user_data_path(&self) -> PathBuf {
        PathBuf::from(&self.user_data_dir)
    }
}

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// 服务器 URL
    pub server_url: String,
    /// 认证密钥
    pub auth_key: String,
    /// 客户端名称
    pub client_name: String,
    /// 自动启动 Chrome
    pub auto_start_chrome: bool,
    /// 自动连接服务器
    pub auto_connect: bool,
    /// 关闭时最小化到托盘
    pub minimize_to_tray: bool,
    /// 启动时最小化
    pub start_minimized: bool,
    /// Chrome 实例列表
    pub chrome_instances: Vec<ChromeInstance>,
    /// 当前活动的实例 ID
    pub active_instance_id: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        // 创建一个默认实例
        let default_instance = ChromeInstance::default_instance();
        let default_id = default_instance.id.clone();

        Self {
            server_url: String::new(),
            auth_key: String::new(),
            client_name: get_device_name(),
            auto_start_chrome: false,
            auto_connect: false,
            minimize_to_tray: true,
            start_minimized: false,
            chrome_instances: vec![default_instance],
            active_instance_id: Some(default_id),
        }
    }
}

impl AppConfig {
    fn config_dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("cdp-bridge")
    }

    fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        if path.exists() {
            let content = std::fs::read_to_string(&path)?;
            let mut config: AppConfig = serde_json::from_str(&content)?;

            // 确保至少有一个实例
            if config.chrome_instances.is_empty() {
                let default_instance = ChromeInstance::default_instance();
                config.active_instance_id = Some(default_instance.id.clone());
                config.chrome_instances.push(default_instance);
            }

            Ok(config)
        } else {
            Ok(Self::default())
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    /// 获取活动实例
    pub fn get_active_instance(&self) -> Option<&ChromeInstance> {
        self.active_instance_id
            .as_ref()
            .and_then(|id| self.chrome_instances.iter().find(|i| &i.id == id))
    }

    /// 根据 ID 获取实例
    pub fn get_instance(&self, id: &str) -> Option<&ChromeInstance> {
        self.chrome_instances.iter().find(|i| i.id == id)
    }

    /// 添加新实例
    pub fn add_instance(&mut self, instance: ChromeInstance) {
        self.chrome_instances.push(instance);
    }

    /// 删除实例
    pub fn remove_instance(&mut self, id: &str) -> bool {
        if let Some(pos) = self.chrome_instances.iter().position(|i| i.id == id) {
            // 不允许删除默认实例
            if self.chrome_instances[pos].is_default {
                return false;
            }
            self.chrome_instances.remove(pos);

            // 如果删除的是活动实例，切换到默认实例
            if self.active_instance_id.as_deref() == Some(id) {
                self.active_instance_id = self.chrome_instances
                    .iter()
                    .find(|i| i.is_default)
                    .map(|i| i.id.clone());
            }
            return true;
        }
        false
    }

    /// 更新实例
    pub fn update_instance(&mut self, id: &str, name: String, port: u16, auto_start: bool) -> bool {
        if let Some(instance) = self.chrome_instances.iter_mut().find(|i| i.id == id) {
            instance.name = name;
            instance.port = port;
            instance.auto_start = auto_start;
            instance.updated_at = current_timestamp();
            return true;
        }
        false
    }

    /// 设置活动实例
    pub fn set_active_instance(&mut self, id: &str) -> bool {
        if self.chrome_instances.iter().any(|i| i.id == id) {
            self.active_instance_id = Some(id.to_string());
            return true;
        }
        false
    }
}

/// 获取设备名称
fn get_device_name() -> String {
    hostname::get()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|_| "Unknown".to_string())
}

/// 获取当前时间戳（毫秒）
fn current_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// 获取 Chrome 实例的基础目录
pub fn chrome_instances_base_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CDP-Bridge")
        .join("ChromeProfiles")
}
