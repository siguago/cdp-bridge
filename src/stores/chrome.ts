import { defineStore } from 'pinia'
import { ref, computed } from 'vue'
import { useTauri } from '@/composables/useTauri'
import type { ChromeInstance, InstanceStatus, StatusType } from '@/types'

export const useChromeStore = defineStore('chrome', () => {
  const tauri = useTauri()

  // 实例列表和状态
  const instances = ref<ChromeInstance[]>([])
  const instanceStatuses = ref<Map<string, InstanceStatus>>(new Map())
  const activeInstanceId = ref<string | null>(null)
  const loading = ref(false)
  const error = ref<string | null>(null)

  // 计算属性：活动实例
  const activeInstance = computed(() => {
    if (!activeInstanceId.value) return null
    return instances.value.find(i => i.id === activeInstanceId.value) || null
  })

  // 计算属性：活动实例状态
  const activeStatus = computed(() => {
    if (!activeInstanceId.value) return null
    return instanceStatuses.value.get(activeInstanceId.value) || null
  })

  // 计算属性：是否有任何实例在运行
  const anyRunning = computed(() => {
    for (const status of instanceStatuses.value.values()) {
      if (status.running) return true
    }
    return false
  })

  // 获取实例的状态类型
  function getInstanceStatusType(instanceId: string): StatusType {
    const status = instanceStatuses.value.get(instanceId)
    if (!status) return 'stopped'
    if (error.value && activeInstanceId.value === instanceId) return 'error'
    return status.running ? 'running' : 'stopped'
  }

  // 获取所有实例
  async function fetchInstances() {
    try {
      instances.value = await tauri.getInstances()
      error.value = null
    } catch (e) {
      error.value = String(e)
    }
  }

  // 获取所有实例状态
  async function fetchAllStatuses() {
    try {
      const statuses = await tauri.getAllInstanceStatus()
      instanceStatuses.value.clear()
      for (const status of statuses) {
        instanceStatuses.value.set(status.instanceId, status)
      }
      error.value = null
    } catch (e) {
      error.value = String(e)
    }
  }

  // 刷新所有数据
  async function refresh() {
    await Promise.all([fetchInstances(), fetchAllStatuses()])
  }

  // 创建新实例
  async function createInstance(name: string, port: number, userDataDir?: string, autoStart?: boolean) {
    loading.value = true
    error.value = null
    try {
      const instance = await tauri.createInstance(name, port, userDataDir, autoStart)
      instances.value.push(instance)
      return instance
    } catch (e) {
      error.value = String(e)
      throw e
    } finally {
      loading.value = false
    }
  }

  // 删除实例
  async function deleteInstance(instanceId: string) {
    loading.value = true
    error.value = null
    try {
      const removed = await tauri.deleteInstance(instanceId)
      if (removed) {
        instances.value = instances.value.filter(i => i.id !== instanceId)
        instanceStatuses.value.delete(instanceId)
      }
      return removed
    } catch (e) {
      error.value = String(e)
      throw e
    } finally {
      loading.value = false
    }
  }

  // 更新实例
  async function updateInstance(instanceId: string, name: string, port: number, autoStart?: boolean) {
    loading.value = true
    error.value = null
    try {
      const updated = await tauri.updateInstance(instanceId, name, port, autoStart)
      if (updated) {
        const instance = instances.value.find(i => i.id === instanceId)
        if (instance) {
          instance.name = name
          instance.port = port
          if (autoStart !== undefined) {
            instance.autoStart = autoStart
          }
        }
      }
      return updated
    } catch (e) {
      error.value = String(e)
      throw e
    } finally {
      loading.value = false
    }
  }

  // 切换自动启动状态
  async function toggleAutoStart(instanceId: string) {
    loading.value = true
    error.value = null
    try {
      const success = await tauri.toggleAutoStart(instanceId)
      if (success) {
        const instance = instances.value.find(i => i.id === instanceId)
        if (instance) {
          instance.autoStart = !instance.autoStart
        }
      }
      return success
    } catch (e) {
      error.value = String(e)
      throw e
    } finally {
      loading.value = false
    }
  }

  // 启动实例
  async function startInstance(instanceId: string) {
    loading.value = true
    error.value = null
    try {
      await tauri.startInstance(instanceId)
      // 刷新该实例状态
      const status = await tauri.getInstanceStatus(instanceId)
      instanceStatuses.value.set(instanceId, status)
    } catch (e) {
      error.value = String(e)
      throw e
    } finally {
      loading.value = false
    }
  }

  // 停止实例
  async function stopInstance(instanceId: string) {
    loading.value = true
    error.value = null
    try {
      await tauri.stopInstance(instanceId)
      // 刷新该实例状态
      const status = await tauri.getInstanceStatus(instanceId)
      instanceStatuses.value.set(instanceId, status)
    } catch (e) {
      error.value = String(e)
      throw e
    } finally {
      loading.value = false
    }
  }

  // 设置活动实例
  async function setActiveInstance(instanceId: string) {
    try {
      const success = await tauri.setActiveInstance(instanceId)
      if (success) {
        activeInstanceId.value = instanceId
      }
      return success
    } catch (e) {
      error.value = String(e)
      throw e
    }
  }

  // 兼容旧API：启动活动实例
  async function start() {
    if (activeInstanceId.value) {
      await startInstance(activeInstanceId.value)
    }
  }

  // 兼容旧API：停止活动实例
  async function stop() {
    if (activeInstanceId.value) {
      await stopInstance(activeInstanceId.value)
    }
  }

  // 兼容旧API：重启活动实例
  async function restart() {
    await stop()
    await start()
  }

  return {
    // 状态
    instances,
    instanceStatuses,
    activeInstanceId,
    activeInstance,
    activeStatus,
    anyRunning,
    loading,
    error,
    // 方法
    getInstanceStatusType,
    fetchInstances,
    fetchAllStatuses,
    refresh,
    createInstance,
    deleteInstance,
    updateInstance,
    startInstance,
    stopInstance,
    setActiveInstance,
    toggleAutoStart,
    // 兼容旧API
    start,
    stop,
    restart,
  }
})
