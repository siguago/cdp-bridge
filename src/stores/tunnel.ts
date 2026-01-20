import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { useTauri } from '@/composables/useTauri'
import type { TunnelSession, StatusType } from '@/types'

export const useTunnelStore = defineStore('tunnel', () => {
  const tauri = useTauri()

  // 状态
  const connected = ref(false)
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
    if (loading.value) return 'connecting'
    return connected.value ? 'connected' : 'disconnected'
  })

  // 获取状态
  async function fetchStatus() {
    try {
      const s = await tauri.getTunnelStatus()
      connected.value = s.connected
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
