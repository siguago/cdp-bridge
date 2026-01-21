import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { useTauri } from '@/composables/useTauri'
import type { TunnelSession, StatusType } from '@/types'

export const useTunnelStore = defineStore('tunnel', () => {
  const tauri = useTauri()

  // 状态
  const connected = ref(false)
  const reconnecting = ref(false)
  const reconnectAttempts = ref(0)
  const nextRetryMs = ref(0)
  const clientId = ref<string | null>(null)
  const serverUrl = ref<string>('')
  const latency = ref<number | null>(null)
  const sessions = ref<TunnelSession[]>([])
  const loading = ref(false)
  const error = ref<string | null>(null)

  // 事件监听器清理函数
  const unlisteners: (() => void)[] = []

  // 计算属性
  const status = computed<StatusType>(() => {
    if (error.value) return 'error'
    if (reconnecting.value) return 'reconnecting'
    if (loading.value) return 'connecting'
    return connected.value ? 'connected' : 'disconnected'
  })

  // 获取状态
  async function fetchStatus() {
    try {
      const s = await tauri.getTunnelStatus()
      connected.value = s.connected
      reconnecting.value = s.reconnecting ?? false
      reconnectAttempts.value = s.reconnectAttempts ?? 0
      nextRetryMs.value = s.nextRetryMs ?? 0
      clientId.value = s.clientId ?? null
      latency.value = s.latencyMs ?? null
      serverUrl.value = s.serverUrl ?? ''
      error.value = null
    } catch (e) {
      error.value = String(e)
    }
  }

  // 获取会话列表
  async function fetchSessions() {
    try {
      sessions.value = await tauri.getTunnelSessions()
    } catch (e) {
      console.error('Failed to fetch sessions:', e)
    }
  }

  // 初始化事件监听
  async function initEventListeners() {
    // 监听会话附加事件
    const unlistenAttach = await tauri.onTunnelSessionAttached((session) => {
      // 添加新会话（避免重复）
      const exists = sessions.value.some((s) => s.id === session.id)
      if (!exists) {
        sessions.value = [...sessions.value, session]
      }
    })
    unlisteners.push(unlistenAttach)

    // 监听会话分离事件
    const unlistenDetach = await tauri.onTunnelSessionDetached((session) => {
      sessions.value = sessions.value.filter((s) => s.id !== session.id)
    })
    unlisteners.push(unlistenDetach)

    // 监听重连中事件
    const unlistenReconnecting = await tauri.onTunnelReconnecting((data) => {
      reconnecting.value = true
      reconnectAttempts.value = data.attempts
      nextRetryMs.value = data.nextRetryMs
      connected.value = false
    })
    unlisteners.push(unlistenReconnecting)

    // 监听重连成功事件
    const unlistenReconnected = await tauri.onTunnelReconnected(() => {
      reconnecting.value = false
      reconnectAttempts.value = 0
      nextRetryMs.value = 0
      fetchStatus()
      fetchSessions()
    })
    unlisteners.push(unlistenReconnected)

    // 监听连接丢失事件
    const unlistenConnectionLost = await tauri.onTunnelConnectionLost((data) => {
      connected.value = false
      console.log('Connection lost:', data.error)
    })
    unlisteners.push(unlistenConnectionLost)
  }

  // 清理事件监听
  function cleanup() {
    unlisteners.forEach((unlisten) => unlisten())
    unlisteners.length = 0
  }

  // 连接隧道
  async function connect(url: string, authKey: string) {
    loading.value = true
    error.value = null
    try {
      await tauri.connectTunnel(url, authKey)
      serverUrl.value = url
      await fetchStatus()
      await fetchSessions()
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  // 断开隧道
  async function disconnect() {
    loading.value = true
    error.value = null
    try {
      await tauri.disconnectTunnel()
      sessions.value = []
      await fetchStatus()
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  // 初始化
  initEventListeners()

  return {
    // 状态
    connected,
    reconnecting,
    reconnectAttempts,
    nextRetryMs,
    clientId,
    serverUrl,
    latency,
    sessions,
    loading,
    error,
    status,
    // 方法
    fetchStatus,
    fetchSessions,
    connect,
    disconnect,
    cleanup,
  }
})
