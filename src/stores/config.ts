import { defineStore } from 'pinia'
import { ref } from 'vue'
import { useTauri } from '@/composables/useTauri'
import type { AppConfig } from '@/types'

export const useConfigStore = defineStore('config', () => {
  const tauri = useTauri()

  // 默认配置
  const config = ref<AppConfig>({
    serverUrl: '',
    authKey: '',
    clientName: '',
    autoStartChrome: true,
    autoConnect: false,
    minimizeToTray: true,
    startMinimized: false,
    chromeInstances: [],
    activeInstanceId: null,
  })

  const loading = ref(false)
  const error = ref<string | null>(null)

  // 加载配置
  async function load() {
    loading.value = true
    try {
      config.value = await tauri.getConfig()
      error.value = null
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  // 保存配置
  async function save() {
    loading.value = true
    try {
      await tauri.saveConfig(config.value)
      error.value = null
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  return {
    config,
    loading,
    error,
    load,
    save,
  }
})
