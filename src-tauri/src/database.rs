use rusqlite::{Connection, Result as SqliteResult, params};
use std::path::PathBuf;

use crate::config::ChromeInstance;
use crate::error::{AppError, Result};

/// SQLite 数据库管理
pub struct Database {
    conn: Connection,
}

impl Database {
    /// 创建数据库连接并初始化 schema
    pub fn new() -> Result<Self> {
        let path = Self::db_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(&path)
            .map_err(|e| AppError::ConfigError(format!("Failed to open database: {}", e)))?;

        let db = Self { conn };
        db.init_schema()?;

        Ok(db)
    }

    /// 获取数据库文件路径
    fn db_path() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("CDP-Bridge")
            .join("data.db")
    }

    /// 初始化数据库 schema
    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(r#"
            CREATE TABLE IF NOT EXISTS chrome_instances (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                port INTEGER NOT NULL,
                user_data_dir TEXT NOT NULL,
                is_default INTEGER DEFAULT 0,
                auto_start INTEGER DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS app_config (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
        "#).map_err(|e| AppError::ConfigError(format!("Failed to initialize schema: {}", e)))?;

        Ok(())
    }

    // =========================================================================
    // Chrome 实例 CRUD
    // =========================================================================

    /// 获取所有 Chrome 实例
    pub fn get_all_instances(&self) -> Result<Vec<ChromeInstance>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, port, user_data_dir, is_default, auto_start, created_at, updated_at
             FROM chrome_instances ORDER BY created_at ASC"
        ).map_err(|e| AppError::ConfigError(format!("Failed to prepare statement: {}", e)))?;

        let instances = stmt.query_map([], |row| {
            Ok(ChromeInstance {
                id: row.get(0)?,
                name: row.get(1)?,
                port: row.get::<_, i64>(2)? as u16,
                user_data_dir: row.get(3)?,
                is_default: row.get::<_, i64>(4)? != 0,
                auto_start: row.get::<_, i64>(5)? != 0,
                created_at: row.get::<_, i64>(6)? as u64,
                updated_at: row.get::<_, i64>(7)? as u64,
            })
        }).map_err(|e| AppError::ConfigError(format!("Failed to query instances: {}", e)))?;

        let mut result = Vec::new();
        for instance in instances {
            result.push(instance.map_err(|e| AppError::ConfigError(format!("Failed to parse instance: {}", e)))?);
        }

        Ok(result)
    }

    /// 根据 ID 获取实例
    pub fn get_instance(&self, id: &str) -> Result<Option<ChromeInstance>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, port, user_data_dir, is_default, auto_start, created_at, updated_at
             FROM chrome_instances WHERE id = ?"
        ).map_err(|e| AppError::ConfigError(format!("Failed to prepare statement: {}", e)))?;

        let mut rows = stmt.query(params![id])
            .map_err(|e| AppError::ConfigError(format!("Failed to query instance: {}", e)))?;

        if let Some(row) = rows.next().map_err(|e| AppError::ConfigError(format!("Failed to fetch row: {}", e)))? {
            Ok(Some(ChromeInstance {
                id: row.get(0).map_err(|e| AppError::ConfigError(format!("Failed to get id: {}", e)))?,
                name: row.get(1).map_err(|e| AppError::ConfigError(format!("Failed to get name: {}", e)))?,
                port: row.get::<_, i64>(2).map_err(|e| AppError::ConfigError(format!("Failed to get port: {}", e)))? as u16,
                user_data_dir: row.get(3).map_err(|e| AppError::ConfigError(format!("Failed to get user_data_dir: {}", e)))?,
                is_default: row.get::<_, i64>(4).map_err(|e| AppError::ConfigError(format!("Failed to get is_default: {}", e)))? != 0,
                auto_start: row.get::<_, i64>(5).map_err(|e| AppError::ConfigError(format!("Failed to get auto_start: {}", e)))? != 0,
                created_at: row.get::<_, i64>(6).map_err(|e| AppError::ConfigError(format!("Failed to get created_at: {}", e)))? as u64,
                updated_at: row.get::<_, i64>(7).map_err(|e| AppError::ConfigError(format!("Failed to get updated_at: {}", e)))? as u64,
            }))
        } else {
            Ok(None)
        }
    }

    /// 插入新实例
    pub fn insert_instance(&self, instance: &ChromeInstance) -> Result<()> {
        self.conn.execute(
            "INSERT INTO chrome_instances (id, name, port, user_data_dir, is_default, auto_start, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                instance.id,
                instance.name,
                instance.port as i64,
                instance.user_data_dir,
                if instance.is_default { 1i64 } else { 0i64 },
                if instance.auto_start { 1i64 } else { 0i64 },
                instance.created_at as i64,
                instance.updated_at as i64,
            ],
        ).map_err(|e| AppError::ConfigError(format!("Failed to insert instance: {}", e)))?;

        Ok(())
    }

    /// 更新实例
    pub fn update_instance(&self, id: &str, name: &str, port: u16, auto_start: bool) -> Result<bool> {
        let updated_at = current_timestamp();
        let rows_affected = self.conn.execute(
            "UPDATE chrome_instances SET name = ?, port = ?, auto_start = ?, updated_at = ? WHERE id = ?",
            params![name, port as i64, if auto_start { 1i64 } else { 0i64 }, updated_at as i64, id],
        ).map_err(|e| AppError::ConfigError(format!("Failed to update instance: {}", e)))?;

        Ok(rows_affected > 0)
    }

    /// 删除实例
    pub fn delete_instance(&self, id: &str) -> Result<bool> {
        // 先检查是否为默认实例
        if let Some(instance) = self.get_instance(id)? {
            if instance.is_default {
                return Ok(false); // 不允许删除默认实例
            }
        }

        let rows_affected = self.conn.execute(
            "DELETE FROM chrome_instances WHERE id = ?",
            params![id],
        ).map_err(|e| AppError::ConfigError(format!("Failed to delete instance: {}", e)))?;

        Ok(rows_affected > 0)
    }

    /// 切换自动启动状态
    pub fn toggle_auto_start(&self, id: &str) -> Result<bool> {
        let updated_at = current_timestamp();
        let rows_affected = self.conn.execute(
            "UPDATE chrome_instances SET auto_start = NOT auto_start, updated_at = ? WHERE id = ?",
            params![updated_at as i64, id],
        ).map_err(|e| AppError::ConfigError(format!("Failed to toggle auto_start: {}", e)))?;

        Ok(rows_affected > 0)
    }

    /// 获取所有自动启动的实例
    pub fn get_auto_start_instances(&self) -> Result<Vec<ChromeInstance>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, port, user_data_dir, is_default, auto_start, created_at, updated_at
             FROM chrome_instances WHERE auto_start = 1 ORDER BY created_at ASC"
        ).map_err(|e| AppError::ConfigError(format!("Failed to prepare statement: {}", e)))?;

        let instances = stmt.query_map([], |row| {
            Ok(ChromeInstance {
                id: row.get(0)?,
                name: row.get(1)?,
                port: row.get::<_, i64>(2)? as u16,
                user_data_dir: row.get(3)?,
                is_default: row.get::<_, i64>(4)? != 0,
                auto_start: row.get::<_, i64>(5)? != 0,
                created_at: row.get::<_, i64>(6)? as u64,
                updated_at: row.get::<_, i64>(7)? as u64,
            })
        }).map_err(|e| AppError::ConfigError(format!("Failed to query instances: {}", e)))?;

        let mut result = Vec::new();
        for instance in instances {
            result.push(instance.map_err(|e| AppError::ConfigError(format!("Failed to parse instance: {}", e)))?);
        }

        Ok(result)
    }

    /// 检查是否有实例
    pub fn has_instances(&self) -> Result<bool> {
        let count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM chrome_instances",
            [],
            |row| row.get(0),
        ).map_err(|e| AppError::ConfigError(format!("Failed to count instances: {}", e)))?;

        Ok(count > 0)
    }

    /// 获取默认实例
    pub fn get_default_instance(&self) -> Result<Option<ChromeInstance>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, port, user_data_dir, is_default, auto_start, created_at, updated_at
             FROM chrome_instances WHERE is_default = 1 LIMIT 1"
        ).map_err(|e| AppError::ConfigError(format!("Failed to prepare statement: {}", e)))?;

        let mut rows = stmt.query([])
            .map_err(|e| AppError::ConfigError(format!("Failed to query default instance: {}", e)))?;

        if let Some(row) = rows.next().map_err(|e| AppError::ConfigError(format!("Failed to fetch row: {}", e)))? {
            Ok(Some(ChromeInstance {
                id: row.get(0).map_err(|e| AppError::ConfigError(format!("Failed to get id: {}", e)))?,
                name: row.get(1).map_err(|e| AppError::ConfigError(format!("Failed to get name: {}", e)))?,
                port: row.get::<_, i64>(2).map_err(|e| AppError::ConfigError(format!("Failed to get port: {}", e)))? as u16,
                user_data_dir: row.get(3).map_err(|e| AppError::ConfigError(format!("Failed to get user_data_dir: {}", e)))?,
                is_default: row.get::<_, i64>(4).map_err(|e| AppError::ConfigError(format!("Failed to get is_default: {}", e)))? != 0,
                auto_start: row.get::<_, i64>(5).map_err(|e| AppError::ConfigError(format!("Failed to get auto_start: {}", e)))? != 0,
                created_at: row.get::<_, i64>(6).map_err(|e| AppError::ConfigError(format!("Failed to get created_at: {}", e)))? as u64,
                updated_at: row.get::<_, i64>(7).map_err(|e| AppError::ConfigError(format!("Failed to get updated_at: {}", e)))? as u64,
            }))
        } else {
            Ok(None)
        }
    }

    // =========================================================================
    // App Config CRUD (键值对存储)
    // =========================================================================

    /// 获取配置值
    pub fn get_config_value(&self, key: &str) -> Result<Option<String>> {
        let result: std::result::Result<String, _> = self.conn.query_row(
            "SELECT value FROM app_config WHERE key = ?",
            params![key],
            |row| row.get(0),
        );

        match result {
            Ok(value) => Ok(Some(value)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(AppError::ConfigError(format!("Failed to get config value: {}", e))),
        }
    }

    /// 设置配置值
    pub fn set_config_value(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO app_config (key, value) VALUES (?, ?)",
            params![key, value],
        ).map_err(|e| AppError::ConfigError(format!("Failed to set config value: {}", e)))?;

        Ok(())
    }

    /// 删除配置值
    pub fn delete_config_value(&self, key: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM app_config WHERE key = ?",
            params![key],
        ).map_err(|e| AppError::ConfigError(format!("Failed to delete config value: {}", e)))?;

        Ok(())
    }

    // =========================================================================
    // 数据迁移
    // =========================================================================

    /// 从 JSON 配置迁移数据
    pub fn migrate_from_json(&self, config_path: &std::path::Path) -> Result<()> {
        if !config_path.exists() {
            return Ok(());
        }

        // 如果数据库已有实例，跳过迁移
        if self.has_instances()? {
            tracing::info!("Database already has instances, skipping migration");
            return Ok(());
        }

        tracing::info!("Migrating from JSON config: {:?}", config_path);

        let content = std::fs::read_to_string(config_path)?;

        // 解析旧格式的配置（不包含 auto_start 和 updated_at）
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct OldAppConfig {
            server_url: String,
            auth_key: String,
            client_name: String,
            auto_start_chrome: bool,
            auto_connect: bool,
            minimize_to_tray: bool,
            start_minimized: bool,
            chrome_instances: Vec<OldChromeInstance>,
            active_instance_id: Option<String>,
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct OldChromeInstance {
            id: String,
            name: String,
            port: u16,
            user_data_dir: String,
            created_at: u64,
            is_default: bool,
        }

        let old_config: OldAppConfig = serde_json::from_str(&content)
            .map_err(|e| AppError::ConfigError(format!("Failed to parse old config: {}", e)))?;

        // 迁移实例
        for old_instance in old_config.chrome_instances {
            let instance = ChromeInstance {
                id: old_instance.id,
                name: old_instance.name,
                port: old_instance.port,
                user_data_dir: old_instance.user_data_dir,
                is_default: old_instance.is_default,
                auto_start: false, // 默认不自动启动
                created_at: old_instance.created_at,
                updated_at: old_instance.created_at,
            };
            self.insert_instance(&instance)?;
        }

        // 迁移配置值
        self.set_config_value("server_url", &old_config.server_url)?;
        self.set_config_value("auth_key", &old_config.auth_key)?;
        self.set_config_value("client_name", &old_config.client_name)?;
        self.set_config_value("auto_start_chrome", &old_config.auto_start_chrome.to_string())?;
        self.set_config_value("auto_connect", &old_config.auto_connect.to_string())?;
        self.set_config_value("minimize_to_tray", &old_config.minimize_to_tray.to_string())?;
        self.set_config_value("start_minimized", &old_config.start_minimized.to_string())?;
        if let Some(active_id) = old_config.active_instance_id {
            self.set_config_value("active_instance_id", &active_id)?;
        }

        tracing::info!("Migration completed successfully");

        // 备份旧配置文件（而不是删除）
        let backup_path = config_path.with_extension("json.bak");
        if let Err(e) = std::fs::rename(config_path, &backup_path) {
            tracing::warn!("Failed to backup old config: {}", e);
        } else {
            tracing::info!("Old config backed up to: {:?}", backup_path);
        }

        Ok(())
    }
}

/// 获取当前时间戳（毫秒）
fn current_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
