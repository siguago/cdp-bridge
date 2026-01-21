<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { useTunnelStore } from '../stores/tunnel'
import { useConfigStore } from '../stores/config'
import ConnectionCard from '../components/server/ConnectionCard.vue'
import { useTauri } from '../composables/useTauri'

const tunnelStore = useTunnelStore()
const configStore = useConfigStore()
const tauri = useTauri()

const testing = ref(false)
const testResult = ref<{ success: boolean; latency_ms?: number; error?: string } | null>(null)
const configDirty = ref(false)

onMounted(() => {
  configStore.load()
})

const serverStatus = computed(() => {
  if (tunnelStore.error) return 'error'
  if (tunnelStore.reconnecting) return 'reconnecting'
  if (tunnelStore.loading) return 'connecting'
  if (tunnelStore.connected) return 'connected'
  return 'disconnected'
})

const serverUrl = computed(() => configStore.config.serverUrl || '')
const authKey = computed(() => configStore.config.authKey || '')

function markDirty() {
  configDirty.value = true
}

async function saveConfig() {
  await configStore.save()
  configDirty.value = false
}

async function connect() {
  if (!serverUrl.value || !authKey.value) {
    alert('请填写服务器地址和认证密钥')
    return
  }
  if (configDirty.value) {
    await saveConfig()
  }
  await tunnelStore.connect(serverUrl.value, authKey.value)
}

async function disconnect() {
  await tunnelStore.disconnect()
}

async function testConnection() {
  if (!serverUrl.value || !authKey.value) {
    alert('请填写服务器地址和认证密钥')
    return
  }
  if (configDirty.value) {
    await saveConfig()
  }

  testing.value = true
  testResult.value = null

  try {
    const result = await tauri.testTunnelConnection(serverUrl.value, authKey.value)
    testResult.value = result
  } catch (e) {
    testResult.value = {
      success: false,
      error: e instanceof Error ? e.message : String(e)
    }
  } finally {
    testing.value = false
  }
}
</script>

<template>
  <div class="page">
    <header class="header">
      <span class="header-title">服务器连接</span>
      <div style="width: 36px;" />
    </header>

    <main class="page-content">
      <!-- Connection Status Card -->
      <section class="section">
        <ConnectionCard
          :status="serverStatus"
          :server-url="serverUrl"
          :latency="tunnelStore.latency"
          :client-id="tunnelStore.clientId"
          :error="tunnelStore.error"
          :reconnect-attempts="tunnelStore.reconnectAttempts"
          :next-retry-ms="tunnelStore.nextRetryMs"
        />
      </section>

      <!-- Actions -->
      <section class="section">
        <div class="space-y-2">
          <button
            v-if="serverStatus === 'connected' || serverStatus === 'reconnecting'"
            class="btn btn-secondary w-full"
            :disabled="tunnelStore.loading"
            @click="disconnect"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <line x1="18" y1="6" x2="6" y2="18" />
              <line x1="6" y1="6" x2="18" y2="18" />
            </svg>
            {{ serverStatus === 'reconnecting' ? '取消重连' : '断开连接' }}
          </button>

          <button
            v-else
            class="btn btn-primary w-full"
            :disabled="tunnelStore.loading || !serverUrl || !authKey"
            @click="connect"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
              <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
            </svg>
            {{ tunnelStore.loading ? '连接中...' : '连接服务器' }}
          </button>

          <button
            class="btn btn-secondary w-full"
            :disabled="testing || !serverUrl || !authKey"
            @click="testConnection"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M22 11.08V12a10 10 0 1 1-5.93-9.14" />
              <polyline points="22 4 12 14.01 9 11.01" />
            </svg>
            {{ testing ? '测试中...' : '测试连接' }}
          </button>
        </div>

        <!-- Test Result -->
        <div
          v-if="testResult"
          class="mt-3 p-3 rounded-lg text-sm"
          :class="testResult.success ? 'bg-green-500/10' : 'bg-red-500/10'"
        >
          <div class="flex items-center gap-2">
            <svg
              v-if="testResult.success"
              class="w-4 h-4 text-green-500"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
            >
              <path d="M22 11.08V12a10 10 0 1 1-5.93-9.14" />
              <polyline points="22 4 12 14.01 9 11.01" />
            </svg>
            <svg
              v-else
              class="w-4 h-4 text-red-500"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
            >
              <circle cx="12" cy="12" r="10" />
              <line x1="15" y1="9" x2="9" y2="15" />
              <line x1="9" y1="9" x2="15" y2="15" />
            </svg>
            <span :class="testResult.success ? 'text-green-500' : 'text-red-500'">
              {{ testResult.success ? '连接成功' : '连接失败' }}
            </span>
          </div>
          <div v-if="testResult.success && testResult.latency_ms" class="mt-1" style="color: var(--text-secondary)">
            延迟: {{ testResult.latency_ms }}ms
          </div>
          <div v-if="testResult.error" class="mt-1 text-red-400">
            {{ testResult.error }}
          </div>
        </div>
      </section>

      <!-- Connection Config -->
      <section class="section">
        <h3 class="section-title">连接配置</h3>
        <div class="card space-y-3">
          <!-- Server URL -->
          <div>
            <label class="block text-sm mb-1.5" style="color: var(--text-secondary)">
              服务器地址
            </label>
            <input
              v-model="configStore.config.serverUrl"
              type="text"
              class="input"
              placeholder="ws://localhost:8000/api/tunnel/ws"
              @input="markDirty"
            />
          </div>

          <!-- Auth Key -->
          <div>
            <label class="block text-sm mb-1.5" style="color: var(--text-secondary)">
              认证密钥
            </label>
            <input
              v-model="configStore.config.authKey"
              type="password"
              class="input"
              placeholder="输入认证密钥"
              @input="markDirty"
            />
          </div>

          <!-- Client Name -->
          <div>
            <label class="block text-sm mb-1.5" style="color: var(--text-secondary)">
              客户端名称
            </label>
            <input
              v-model="configStore.config.clientName"
              type="text"
              class="input"
              placeholder="我的电脑"
              @input="markDirty"
            />
          </div>
        </div>

        <!-- Save indicator -->
        <div v-if="configDirty" class="mt-2 text-xs text-center" style="color: var(--text-muted)">
          配置已修改，连接或测试时自动保存
        </div>
      </section>
    </main>
  </div>
</template>
