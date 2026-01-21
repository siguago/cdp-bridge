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
  })

  // 开机自启动状态（单独管理，由 autostart 插件处理）
  const appAutostart = ref(false)

  const loading = ref(false)
  const error = ref<string | null>(null)

  // 加载开机自启动状态
  async function loadAppAutostart() {
    try {
      appAutostart.value = await tauri.getAppAutostart()
    } catch (e) {
      console.error('Failed to load app autostart status:', e)
    }
  }

  // 设置开机自启动
  async function setAppAutostart(enabled: boolean) {
    try {
      await tauri.setAppAutostart(enabled)
      appAutostart.value = enabled
    } catch (e) {
      error.value = String(e)
      throw e
    }
  }

  // 加载配置
  async function load() {
    loading.value = true
    try {
      config.value = await tauri.getConfig()
      await loadAppAutostart()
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
    appAutostart,
    loading,
    error,
    load,
    save,
    setAppAutostart,
  }
})
