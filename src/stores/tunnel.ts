import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { useTauri } from '@/composables/useTauri'
import type { StatusType } from '@/types'

export const useTunnelStore = defineStore('tunnel', () => {
  const tauri = useTauri()

  // 状态
  const connected = ref(false)
  const reconnecting = ref(false)
  const reconnectAttempts = ref(0)
  const nextRetryMs = ref(0)
  const bridgeId = ref<string | null>(null)
  const serverUrl = ref<string>('')
  const latency = ref<number | null>(null)
  const loading = ref(false)
  const error = ref<string | null>(null)

  // 事件监听器清理函数
  const unlisteners: (() => void)[] = []
  let initialized = false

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
      bridgeId.value = s.bridgeId ?? null
      latency.value = s.latencyMs ?? null
      serverUrl.value = s.serverUrl ?? ''
      error.value = null
    } catch (e) {
      error.value = String(e)
    }
  }

  // 初始化事件监听
  async function initEventListeners() {
    // Prevent duplicate initialization
    if (initialized) {
      return
    }
    initialized = true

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
    initialized = false
  }

  // 重置状态（用于应用重启后重新连接）
  function reset() {
    connected.value = false
    reconnecting.value = false
    reconnectAttempts.value = 0
    nextRetryMs.value = 0
    bridgeId.value = null
    serverUrl.value = ''
    latency.value = null
    loading.value = false
    error.value = null
  }

  // 连接隧道
  async function connect(url: string, authKey: string) {
    loading.value = true
    error.value = null
    try {
      await tauri.connectTunnel(url, authKey)
      serverUrl.value = url
      await fetchStatus()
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
    bridgeId,
    serverUrl,
    latency,
    loading,
    error,
    status,
    // 方法
    fetchStatus,
    connect,
    disconnect,
    cleanup,
    reset,
  }
})
