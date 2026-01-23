<script setup lang="ts">
import { ref, onMounted } from 'vue'
import { useConfigStore } from '@/stores/config'
import { useTauri, normalizePath } from '@/composables/useTauri'

const emit = defineEmits<{
  close: []
}>()

const configStore = useConfigStore()
const tauri = useTauri()

const logsDir = ref('')
const logsError = ref('')

onMounted(async () => {
  configStore.load()
  try {
    logsDir.value = normalizePath(await tauri.getLogsDir())
  } catch (e) {
    console.error('Failed to get logs directory:', e)
    logsDir.value = '(无法获取)'
  }
})

async function handleSave() {
  await configStore.save()
  emit('close')
}

async function toggleAppAutostart() {
  await configStore.setAppAutostart(!configStore.appAutostart)
}

async function openLogsFolder() {
  logsError.value = ''
  try {
    await tauri.openLogsFolder()
  } catch (e) {
    console.error('Failed to open logs folder:', e)
    logsError.value = '打开失败'
    // 3秒后自动清除错误提示
    setTimeout(() => { logsError.value = '' }, 3000)
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background: rgba(0, 0, 0, 0.6);"
      @click.self="$emit('close')"
    >
      <div class="card w-full max-w-sm" @click.stop>
        <!-- Header -->
        <div class="flex items-center justify-between mb-4">
          <h2 class="text-lg font-semibold">设置</h2>
          <button class="btn btn-ghost btn-xs" @click="$emit('close')">
            <svg class="w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <line x1="18" y1="6" x2="6" y2="18" />
              <line x1="6" y1="6" x2="18" y2="18" />
            </svg>
          </button>
        </div>

        <!-- Content -->
        <div class="space-y-4 max-h-80 overflow-y-auto">
          <!-- Behavior Section -->
          <div class="section">
            <div class="card space-y-3">
              <!-- App Autostart (System Boot) -->
              <div class="flex items-center justify-between">
                <span class="text-sm">开机自启动</span>
                <button
                  class="switch"
                  :data-checked="configStore.appAutostart"
                  @click="toggleAppAutostart"
                >
                  <span class="switch-thumb" />
                </button>
              </div>

              <!-- Auto Start Chrome -->
              <div class="flex items-center justify-between">
                <span class="text-sm">启动时自动打开 Chrome</span>
                <button
                  class="switch"
                  :data-checked="configStore.config.autoStartChrome"
                  @click="configStore.config.autoStartChrome = !configStore.config.autoStartChrome"
                >
                  <span class="switch-thumb" />
                </button>
              </div>

              <!-- Auto Connect -->
              <div class="flex items-center justify-between">
                <span class="text-sm">自动连接服务器</span>
                <button
                  class="switch"
                  :data-checked="configStore.config.autoConnect"
                  @click="configStore.config.autoConnect = !configStore.config.autoConnect"
                >
                  <span class="switch-thumb" />
                </button>
              </div>

              <!-- Minimize to Tray -->
              <div class="flex items-center justify-between">
                <span class="text-sm">关闭时最小化到托盘</span>
                <button
                  class="switch"
                  :data-checked="configStore.config.minimizeToTray"
                  @click="configStore.config.minimizeToTray = !configStore.config.minimizeToTray"
                >
                  <span class="switch-thumb" />
                </button>
              </div>

              <!-- Start Minimized -->
              <div class="flex items-center justify-between">
                <span class="text-sm">启动时最小化</span>
                <button
                  class="switch"
                  :data-checked="configStore.config.startMinimized"
                  @click="configStore.config.startMinimized = !configStore.config.startMinimized"
                >
                  <span class="switch-thumb" />
                </button>
              </div>
            </div>
          </div>

          <!-- Logs Section -->
          <div class="section">
            <div class="card">
              <div class="text-xs text-gray-500 mb-2 truncate" :title="logsDir">
                日志位置: {{ logsDir }}
              </div>
              <button
                class="btn btn-secondary btn-sm w-full flex items-center justify-center gap-2"
                @click="openLogsFolder"
              >
                <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                  <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
                </svg>
                打开日志文件夹
              </button>
              <div v-if="logsError" class="text-xs mt-1" style="color: var(--danger)">
                {{ logsError }}
              </div>
            </div>
          </div>
        </div>

        <!-- Actions -->
        <div class="flex gap-3 mt-4">
          <button
            class="btn btn-secondary flex-1"
            :disabled="configStore.loading"
            @click="$emit('close')"
          >
            取消
          </button>
          <button
            class="btn btn-primary flex-1"
            :disabled="configStore.loading"
            @click="handleSave"
          >
            {{ configStore.loading ? '保存中...' : '保存' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
