use parking_lot::RwLock;
use std::collections::HashMap;
use std::process::{Child, Command};
use std::time::Duration;

use crate::cdp::CDPClient;
use crate::config::ChromeInstance;
use crate::error::{AppError, Result};

use super::detect_chrome;

/// 检查端口是否可用（未被占用）
fn is_port_available(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// 运行中的 Chrome 进程信息
struct RunningChrome {
    /// 如果是本程序启动的，有进程句柄；如果是外部启动的，为 None
    process: Option<Child>,
    instance_id: String,
    port: u16,
}

/// Chrome 管理器 - 支持多实例
pub struct ChromeManager {
    /// 运行中的 Chrome 进程 (instance_id -> RunningChrome)
    processes: RwLock<HashMap<String, RunningChrome>>,
}

impl ChromeManager {
    pub fn new() -> Self {
        Self {
            processes: RwLock::new(HashMap::new()),
        }
    }

    /// 启动指定实例的 Chrome
    pub async fn start_instance(&self, instance: &ChromeInstance) -> Result<()> {
        // 1. 检查内存中是否已追踪该实例（防止重复点击）
        if self.is_instance_running(&instance.id) {
            tracing::info!("Chrome instance {} is already running", instance.name);
            return Ok(());
        }

        // 2. 检查端口是否被占用
        if !is_port_available(instance.port) {
            // 端口被占用，检查是否是已开启 CDP 的 Chrome 进程
            if self.check_cdp_available(instance.port).await {
                // 是 Chrome CDP 端口，直接作为外部实例连接
                tracing::info!(
                    "Port {} is used by an existing Chrome with CDP enabled, attaching to it",
                    instance.port
                );

                // 保存为外部实例（无进程句柄）
                {
                    let mut processes = self.processes.write();
                    processes.insert(
                        instance.id.clone(),
                        RunningChrome {
                            process: None, // 外部实例没有进程句柄
                            instance_id: instance.id.clone(),
                            port: instance.port,
                        },
                    );
                }

                tracing::info!(
                    "Chrome instance '{}' attached to existing Chrome on port {}",
                    instance.name,
                    instance.port
                );
                return Ok(());
            } else {
                // 不是 Chrome CDP 端口，报告端口占用错误
                tracing::warn!(
                    "Port {} is in use by a non-Chrome process",
                    instance.port
                );
                return Err(AppError::PortInUse(instance.port));
            }
        }

        let chrome_path = detect_chrome().ok_or(AppError::ChromeNotFound)?;
        tracing::info!("Found Chrome at: {:?}", chrome_path);
        tracing::info!(
            "Starting instance '{}' on port {} with user data dir: {}",
            instance.name,
            instance.port,
            instance.user_data_dir
        );

        // 创建用户数据目录
        let user_data_path = instance.user_data_path();
        if let Some(parent) = user_data_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let mut cmd = Command::new(&chrome_path);

        // 通用参数
        cmd.arg(format!("--remote-debugging-port={}", instance.port))
            .arg(format!("--user-data-dir={}", instance.user_data_dir))
            .arg("--no-first-run")
            .arg("--no-default-browser-check");

        // 平台特定配置
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        // 启动进程
        let child = cmd
            .spawn()
            .map_err(|e| AppError::ChromeStartFailed(e.to_string()))?;

        let pid = child.id();
        tracing::info!("Chrome process started with PID: {}", pid);

        // 保存进程
        {
            let mut processes = self.processes.write();
            processes.insert(
                instance.id.clone(),
                RunningChrome {
                    process: Some(child), // 本程序启动的实例有进程句柄
                    instance_id: instance.id.clone(),
                    port: instance.port,
                },
            );
        }

        // 等待 CDP 就绪
        self.wait_for_cdp_ready(instance.port).await?;

        tracing::info!(
            "Chrome instance '{}' is ready on port {}",
            instance.name,
            instance.port
        );
        Ok(())
    }

    /// 停止指定实例的 Chrome
    pub async fn stop_instance(&self, instance_id: &str) -> Result<()> {
        // 取出进程
        let running = {
            let mut processes = self.processes.write();
            processes.remove(instance_id)
        };

        if let Some(running) = running {
            match running.process {
                Some(mut child) => {
                    // 本程序启动的实例，正常关闭
                    tracing::info!("Stopping Chrome instance: {}", instance_id);

                    let pid = child.id();

                    // 优雅关闭
                    #[cfg(target_os = "macos")]
                    {
                        unsafe {
                            libc::kill(pid as i32, libc::SIGTERM);
                        }
                    }

                    #[cfg(target_os = "windows")]
                    {
                        let _ = child.kill();
                    }

                    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                    {
                        let _ = child.kill();
                    }

                    // 等待进程退出
                    let wait_result = tokio::time::timeout(
                        Duration::from_secs(5),
                        tokio::task::spawn_blocking(move || {
                            for _ in 0..50 {
                                match child.try_wait() {
                                    Ok(Some(_)) => return true,
                                    Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                                    Err(_) => return true,
                                }
                            }
                            let _ = child.kill();
                            false
                        }),
                    )
                    .await;

                    match wait_result {
                        Ok(Ok(graceful)) => {
                            if graceful {
                                tracing::info!("Chrome instance {} stopped gracefully", instance_id);
                            } else {
                                tracing::warn!("Chrome instance {} was force killed", instance_id);
                            }
                        }
                        _ => {
                            tracing::warn!(
                                "Timeout waiting for Chrome instance {} to stop",
                                instance_id
                            );
                        }
                    }
                }
                None => {
                    // 外部启动的实例，无法关闭，只是从追踪列表中移除
                    tracing::info!(
                        "Detaching from external Chrome instance {} (port {}). \
                         Note: The Chrome process was not started by this app and will continue running.",
                        instance_id,
                        running.port
                    );
                }
            }
        }

        Ok(())
    }

    /// 停止所有实例
    pub async fn stop_all(&self) -> Result<()> {
        let instance_ids: Vec<String> = {
            let processes = self.processes.read();
            processes.keys().cloned().collect()
        };

        for id in instance_ids {
            self.stop_instance(&id).await?;
        }

        Ok(())
    }

    /// 检查实例是否在运行
    pub fn is_instance_running(&self, instance_id: &str) -> bool {
        let mut processes = self.processes.write();

        if let Some(running) = processes.get_mut(instance_id) {
            match &mut running.process {
                Some(child) => {
                    // 本程序启动的实例，通过进程句柄检查
                    match child.try_wait() {
                        Ok(Some(_)) => {
                            // 进程已退出
                            processes.remove(instance_id);
                            false
                        }
                        Ok(None) => true, // 仍在运行
                        Err(_) => {
                            processes.remove(instance_id);
                            false
                        }
                    }
                }
                None => {
                    // 外部实例，通过端口检查（端口被占用说明还在运行）
                    if is_port_available(running.port) {
                        // 端口已释放，Chrome 已退出
                        processes.remove(instance_id);
                        false
                    } else {
                        true // 端口仍被占用，Chrome 还在运行
                    }
                }
            }
        } else {
            false
        }
    }

    /// 等待 CDP 端口就绪
    async fn wait_for_cdp_ready(&self, port: u16) -> Result<()> {
        let url = format!("http://127.0.0.1:{}/json/version", port);

        for i in 0..30 {
            match reqwest::get(&url).await {
                Ok(resp) if resp.status().is_success() => {
                    return Ok(());
                }
                _ => {
                    tracing::debug!("Waiting for CDP on port {}... attempt {}/30", port, i + 1);
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }

        Err(AppError::ChromeStartupTimeout)
    }

    /// 检查端口是否为 Chrome CDP 端口
    async fn check_cdp_available(&self, port: u16) -> bool {
        let url = format!("http://127.0.0.1:{}/json/version", port);

        match reqwest::get(&url).await {
            Ok(resp) if resp.status().is_success() => {
                // 进一步验证返回的内容是否包含 Chrome/Chromium 信息
                if let Ok(text) = resp.text().await {
                    // CDP 的 /json/version 应该返回包含 "Browser" 字段的 JSON
                    text.contains("Browser") || text.contains("webSocketDebuggerUrl")
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// 获取实例状态
    pub async fn get_instance_status(&self, instance: &ChromeInstance) -> InstanceStatus {
        let running = self.is_instance_running(&instance.id);
        let mut targets = vec![];

        if running {
            if let Ok(t) = CDPClient::get_targets(instance.port).await {
                targets = t;
            }
        }

        InstanceStatus {
            instance_id: instance.id.clone(),
            name: instance.name.clone(),
            port: instance.port,
            user_data_dir: instance.user_data_dir.clone(),
            running,
            tab_count: targets.len(),
            targets,
            is_default: instance.is_default,
        }
    }

    /// 获取所有运行中实例的 ID
    pub fn get_running_instance_ids(&self) -> Vec<String> {
        let processes = self.processes.read();
        processes.keys().cloned().collect()
    }
}

/// 实例状态
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceStatus {
    pub instance_id: String,
    pub name: String,
    pub port: u16,
    pub user_data_dir: String,
    pub running: bool,
    pub tab_count: usize,
    pub targets: Vec<crate::cdp::ChromeTarget>,
    pub is_default: bool,
}

/// 旧的 ChromeStatus 保持兼容
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeStatus {
    pub running: bool,
    pub port: u16,
    pub tab_count: usize,
    pub targets: Vec<crate::cdp::ChromeTarget>,
}

impl From<InstanceStatus> for ChromeStatus {
    fn from(status: InstanceStatus) -> Self {
        Self {
            running: status.running,
            port: status.port,
            tab_count: status.tab_count,
            targets: status.targets,
        }
    }
}
