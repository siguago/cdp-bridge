import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { ChromeStatus, TunnelStatus, TunnelSession, AppConfig, ChromeInstance, InstanceStatus } from '@/types'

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
    setActiveInstance: (instanceId: string) =>
      invoke<boolean>('set_active_instance', { instanceId }),
    toggleAutoStart: (instanceId: string) =>
      invoke<boolean>('toggle_auto_start', { instanceId }),
    getAutoStartInstances: () =>
      invoke<ChromeInstance[]>('get_auto_start_instances'),

    // 旧的兼容命令（操作活动实例）
    startChrome: () => invoke<void>('start_chrome'),
    stopChrome: () => invoke<void>('stop_chrome'),
    getChromeStatus: () => invoke<ChromeStatus>('get_chrome_status'),

    // 隧道相关命令
    connectTunnel: (serverUrl: string, authKey: string) =>
      invoke<void>('connect_tunnel', { serverUrl, authKey }),
    disconnectTunnel: () => invoke<void>('disconnect_tunnel'),
    getTunnelStatus: () => invoke<TunnelStatus>('get_tunnel_status'),
    getTunnelSessions: () => invoke<TunnelSession[]>('get_tunnel_sessions'),
    testTunnelConnection: (serverUrl: string, authKey: string) =>
      invoke<{ success: boolean; latency_ms?: number; error?: string }>('test_tunnel_connection', { serverUrl, authKey }),

    // 配置相关命令
    getConfig: () => invoke<AppConfig>('get_config'),
    saveConfig: (config: AppConfig) => invoke<void>('save_config', { config }),

    // 工具命令
    getChromeProfilesBaseDir: () => invoke<string>('get_chrome_profiles_base_dir'),

    // 事件监听
    onChromeStatusChange: (callback: (status: ChromeStatus) => void): Promise<UnlistenFn> =>
      listen<ChromeStatus>('chrome-status-changed', (event) => callback(event.payload)),

    onTunnelStatusChange: (callback: (status: TunnelStatus) => void): Promise<UnlistenFn> =>
      listen<TunnelStatus>('tunnel-status-changed', (event) => callback(event.payload)),

    onTunnelSessionAttached: (callback: (session: TunnelSession) => void): Promise<UnlistenFn> =>
      listen<TunnelSession>('tunnel-session-attached', (event) => callback(event.payload)),

    onTunnelSessionDetached: (callback: (session: TunnelSession) => void): Promise<UnlistenFn> =>
      listen<TunnelSession>('tunnel-session-detached', (event) => callback(event.payload)),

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
