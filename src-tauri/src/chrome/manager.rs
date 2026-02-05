use parking_lot::RwLock;
use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::cdp::CDPClient;
use crate::config::ChromeInstance;
use crate::error::{AppError, Result};

use super::detect_chrome;

/// Normalize path for Chrome command line arguments
/// - Converts backslashes to forward slashes on Windows
/// - Handles paths with spaces and special characters
#[allow(dead_code)] // Used conditionally on Windows
fn normalize_path_for_chrome(path: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        // Chrome on Windows accepts forward slashes, which avoids escaping issues
        // and handles Unicode paths better
        path.replace('\\', "/")
    }

    #[cfg(not(target_os = "windows"))]
    {
        path.to_string()
    }
}

/// Get the short path (8.3 format) on Windows for paths with special characters
/// Falls back to original path if conversion fails
#[cfg(target_os = "windows")]
fn get_short_path_if_needed(path: &str) -> String {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    // Check if path contains non-ASCII characters
    if path.is_ascii() {
        return normalize_path_for_chrome(path);
    }

    // Try to get short path for non-ASCII paths
    let wide_path: Vec<u16> = Path::new(path)
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut short_path = vec![0u16; 260];
    let len = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(
            wide_path.as_ptr(),
            short_path.as_mut_ptr(),
            short_path.len() as u32,
        )
    };

    if len > 0 && (len as usize) < short_path.len() {
        short_path.truncate(len as usize);
        let short_path_str = OsString::from_wide(&short_path)
            .to_string_lossy()
            .to_string();
        tracing::debug!(
            "Converted path '{}' to short path '{}'",
            path,
            short_path_str
        );
        normalize_path_for_chrome(&short_path_str)
    } else {
        // Fallback to normalized original path
        tracing::debug!(
            "Could not get short path for '{}', using normalized path",
            path
        );
        normalize_path_for_chrome(path)
    }
}

/// Get the user data dir argument for Chrome
fn get_user_data_dir_arg(user_data_dir: &str) -> String {
    #[cfg(target_os = "windows")]
    {
        get_short_path_if_needed(user_data_dir)
    }

    #[cfg(not(target_os = "windows"))]
    {
        user_data_dir.to_string()
    }
}

/// 检查端口是否可用（未被占用）
fn check_port_available(port: u16) -> std::io::Result<()> {
    std::net::TcpListener::bind(("127.0.0.1", port)).map(|_| ())
}

/// 运行中的 Chrome 进程信息
struct RunningChrome {
    /// 如果是本程序启动的，有进程句柄；如果是外部启动的，为 None
    process: Option<Child>,
    #[allow(dead_code)] // Used for debugging/logging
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
        if let Err(e) = check_port_available(instance.port) {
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
                let msg = if e.kind() == std::io::ErrorKind::PermissionDenied {
                    #[cfg(target_os = "windows")]
                    {
                        format!("端口 {} 访问被拒绝 (可能被系统或 Hyper-V 保留)", instance.port)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        format!("端口 {} 访问被拒绝 (权限不足)", instance.port)
                    }
                } else if e.kind() == std::io::ErrorKind::AddrInUse {
                    "地址已被占用".to_string()
                } else {
                    format!("绑定失败: {}", e)
                };

                tracing::warn!(
                    "Port {} unavailable: {}",
                    instance.port,
                    msg
                );
                return Err(AppError::PortInUse(instance.port, msg));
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

        // Normalize user data dir for Chrome (handles spaces, Unicode, backslashes)
        let normalized_user_data_dir = get_user_data_dir_arg(&instance.user_data_dir);
        tracing::debug!(
            "Using normalized user data dir: {}",
            normalized_user_data_dir
        );

        // 抑制 Chrome 的 stdout/stderr 输出（Google Updater、Crashpad 等无关日志）
        cmd.stdout(Stdio::null()).stderr(Stdio::null());

        // 通用参数
        cmd.arg(format!("--remote-debugging-port={}", instance.port))
            .arg(format!("--user-data-dir={}", normalized_user_data_dir))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            // 反检测参数
            .arg("--disable-blink-features=AutomationControlled") // 隐藏 navigator.webdriver
            .arg("--disable-infobars") // 隐藏"Chrome 正受到自动测试软件的控制"提示栏
            // 防止后台 Tab 被节流，保持页面活跃
            .arg("--disable-background-timer-throttling")
            .arg("--disable-backgrounding-occluded-windows")
            .arg("--disable-renderer-backgrounding")
            // 其他有用的参数
            .arg("--disable-hang-monitor") // 禁用页面无响应检测
            .arg("--disable-prompt-on-repost") // 禁用重新提交表单确认
            .arg("--disable-sync") // 禁用 Chrome 同步
            .arg("--metrics-recording-only") // 禁用指标上报
            .arg("--no-pings"); // 禁用超链接审计 ping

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

                    // Graceful shutdown - platform-specific implementations
                    // macOS/Linux: Send SIGTERM for graceful shutdown
                    // Windows: Use TerminateProcess (via child.kill()) as Windows doesn't have SIGTERM
                    #[cfg(target_os = "macos")]
                    {
                        // SIGTERM allows Chrome to save state and close gracefully
                        let pid = child.id();
                        unsafe {
                            libc::kill(pid as i32, libc::SIGTERM);
                        }
                    }

                    #[cfg(target_os = "windows")]
                    {
                        // Windows doesn't support Unix signals
                        // child.kill() calls TerminateProcess which is immediate
                        // Chrome will still attempt to save session data in most cases
                        let _ = child.kill();
                    }

                    #[cfg(target_os = "linux")]
                    {
                        // Use SIGTERM on Linux for graceful shutdown
                        unsafe {
                            libc::kill(pid as i32, libc::SIGTERM);
                        }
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
                    if check_port_available(running.port).is_ok() {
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
        }
    }

    /// 获取所有运行中实例的 ID
    #[allow(dead_code)] // May be used in future features
    pub fn get_running_instance_ids(&self) -> Vec<String> {
        let processes = self.processes.read();
        processes.keys().cloned().collect()
    }

    /// 检查并返回已崩溃的实例 ID 列表（仅检查 processes HashMap 中由本程序启动的实例）
    /// 同时从 processes 中移除这些崩溃的实例
    pub fn check_and_remove_crashed(&self) -> Vec<String> {
        let mut crashed_ids = Vec::new();
        let mut processes = self.processes.write();

        // Collect crashed instance IDs
        let ids_to_check: Vec<String> = processes.keys().cloned().collect();

        for id in ids_to_check {
            if let Some(running) = processes.get_mut(&id) {
                let is_crashed = match &mut running.process {
                    Some(child) => {
                        // Process started by this app - check if it has exited
                        match child.try_wait() {
                            Ok(Some(_exit_status)) => {
                                // Process has exited (crashed or closed)
                                tracing::debug!(
                                    "Chrome instance {} (port {}) has exited",
                                    id,
                                    running.port
                                );
                                true
                            }
                            Ok(None) => false, // Still running
                            Err(_) => {
                                // Error checking process - assume crashed
                                true
                            }
                        }
                    }
                    None => {
                        // External instance - check if port is still in use
                        if check_port_available(running.port).is_ok() {
                            // Port is available, Chrome has exited
                            tracing::debug!(
                                "External Chrome instance {} (port {}) has exited",
                                id,
                                running.port
                            );
                            true
                        } else {
                            false // Still running
                        }
                    }
                };

                if is_crashed {
                    crashed_ids.push(id.clone());
                }
            }
        }

        // Remove crashed instances from tracking
        for id in &crashed_ids {
            processes.remove(id);
        }

        crashed_ids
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
}

/// 旧的 ChromeStatus 保持兼容
#[allow(dead_code)] // Kept for backward compatibility
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChromeStatus {
    pub running: bool,
    pub port: u16,
    pub tab_count: usize,
    pub targets: Vec<crate::cdp::ChromeTarget>,
}

#[allow(dead_code)] // Kept for backward compatibility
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
