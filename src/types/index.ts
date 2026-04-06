// Chrome 相关类型
export interface ChromeTarget {
  id: string
  type: string
  title: string
  url: string
  webSocketDebuggerUrl?: string
}

export interface ChromeStatus {
  running: boolean
  port: number
  tabCount: number
  targets: ChromeTarget[]
}

// Chrome 实例配置
export interface ChromeInstance {
  id: string
  name: string
  port: number
  userDataDir: string
  autoStart: boolean
  createdAt: number
  updatedAt: number
}

// Chrome 实例状态
export interface InstanceStatus {
  instanceId: string
  name: string
  port: number
  userDataDir: string
  running: boolean
  tabCount: number
  targets: ChromeTarget[]
}

// 隧道相关类型
export interface TunnelStatus {
  connected: boolean
  reconnecting: boolean
  reconnectAttempts: number
  nextRetryMs: number
  bridgeId?: string
  latencyMs?: number
  serverUrl?: string
  stateVersion?: number
}

// 配置相关类型
export interface AppConfig {
  serverUrl: string
  authKey: string
  clientName: string
  autoStartChrome: boolean
  autoConnect: boolean
  minimizeToTray: boolean
  startMinimized: boolean
  chromeInstances: ChromeInstance[]
}

// 状态类型
export type StatusType = 'running' | 'connected' | 'stopped' | 'disconnected' | 'error' | 'connecting' | 'reconnecting'
