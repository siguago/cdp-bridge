import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { TunnelStatus, AppConfig, ChromeInstance, InstanceStatus, ChromeStatus } from '@/types'

/**
 * Normalize path separators for consistent display
 * Converts backslashes to forward slashes for cross-platform consistency
 */
export function normalizePath(path: string): string {
  return path.replace(/\\/g, '/')
}

/**
 * Format path for display - truncates long paths with ellipsis
 */
export function formatPathForDisplay(path: string, maxLength = 50): string {
  const normalized = normalizePath(path)
  if (normalized.length <= maxLength) {
    return normalized
  }
  // Keep the last part of the path visible
  const parts = normalized.split('/')
  const filename = parts.pop() || ''
  const dir = parts.join('/')

  if (filename.length >= maxLength - 3) {
    return '...' + filename.slice(-(maxLength - 3))
  }

  const remainingLength = maxLength - filename.length - 4 // 4 for ".../""
  return '...' + dir.slice(-remainingLength) + '/' + filename
}

export function useTauri() {
  return {
    // Chrome 实例管理命令
    getInstances: () => invoke<ChromeInstance[]>('get_chrome_instances'),
    getAllInstanceStatus: () => invoke<InstanceStatus[]>('get_all_instance_status'),
    createInstance: (name: string, port: number, userDataDir?: string, autoStart?: boolean) =>
      invoke<ChromeInstance>('create_chrome_instance', { name, port, userDataDir, autoStart: autoStart ?? false }),
    deleteInstance: (instanceId: string) =>
      invoke<boolean>('delete_chrome_instance', { instanceId }),
    updateInstance: (instanceId: string, name: string, port: number, autoStart?: boolean) =>
      invoke<boolean>('update_chrome_instance', { instanceId, name, port, autoStart: autoStart ?? false }),
    startInstance: (instanceId: string) =>
      invoke<void>('start_chrome_instance', { instanceId }),
    stopInstance: (instanceId: string) =>
      invoke<void>('stop_chrome_instance', { instanceId }),
    getInstanceStatus: (instanceId: string) =>
      invoke<InstanceStatus>('get_instance_status', { instanceId }),
    toggleAutoStart: (instanceId: string) =>
      invoke<boolean>('toggle_auto_start', { instanceId }),
    getAutoStartInstances: () =>
      invoke<ChromeInstance[]>('get_auto_start_instances'),

    // 隧道相关命令
    connectTunnel: (serverUrl: string, authKey: string) =>
      invoke<void>('connect_tunnel', { serverUrl, authKey }),
    disconnectTunnel: () => invoke<void>('disconnect_tunnel'),
    getTunnelStatus: () => invoke<TunnelStatus>('get_tunnel_status'),
    testTunnelConnection: (serverUrl: string, authKey: string) =>
      invoke<{ success: boolean; latency_ms?: number; error?: string }>('test_tunnel_connection', { serverUrl, authKey }),

    // 配置相关命令
    getConfig: () => invoke<AppConfig>('get_config'),
    saveConfig: (config: AppConfig) => invoke<void>('save_config', { config }),

    // 工具命令
    getChromeProfilesBaseDir: () => invoke<string>('get_chrome_profiles_base_dir'),

    // 开机自启动命令
    getAppAutostart: () => invoke<boolean>('get_app_autostart'),
    setAppAutostart: (enabled: boolean) => invoke<void>('set_app_autostart', { enabled }),

    // 日志命令
    getLogsDir: () => invoke<string>('get_logs_dir'),
    openLogsFolder: () => invoke<void>('open_logs_folder'),

    // 事件监听
    onChromeStatusChange: (callback: (status: ChromeStatus) => void): Promise<UnlistenFn> =>
      listen<ChromeStatus>('chrome-status-changed', (event) => callback(event.payload)),

    onTunnelStatusChange: (callback: (status: TunnelStatus) => void): Promise<UnlistenFn> =>
      listen<TunnelStatus>('tunnel-status-changed', (event) => callback(event.payload)),

    // Tunnel reconnection events
    onTunnelReconnecting: (callback: (data: { attempts: number; nextRetryMs: number }) => void): Promise<UnlistenFn> =>
      listen<{ attempts: number; nextRetryMs: number }>('tunnel-reconnecting', (event) => callback(event.payload)),

    onTunnelReconnected: (callback: () => void): Promise<UnlistenFn> =>
      listen('tunnel-reconnected', () => callback()),

    onTunnelConnectionLost: (callback: (data: { error: string }) => void): Promise<UnlistenFn> =>
      listen<{ error: string }>('tunnel-connection-lost', (event) => callback(event.payload)),

    onLog: (callback: (log: { level: string; message: string }) => void): Promise<UnlistenFn> =>
      listen<{ level: string; message: string }>('log', (event) => callback(event.payload)),
  }
}
