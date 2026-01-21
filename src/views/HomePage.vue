<script setup lang="ts">
import { computed, inject } from 'vue'
import { useRouter } from 'vue-router'
import { useChromeStore } from '../stores/chrome'
import { useTunnelStore } from '../stores/tunnel'

const router = useRouter()
const chromeStore = useChromeStore()
const tunnelStore = useTunnelStore()

const openSettings = inject<() => void>('openSettings', () => {})

const chromeStatus = computed(() => {
  if (chromeStore.error) return 'error'
  if (chromeStore.loading) return 'connecting'
  if (chromeStore.anyRunning) return 'running'
  return 'stopped'
})

const serverStatus = computed(() => {
  if (tunnelStore.error) return 'error'
  if (tunnelStore.loading) return 'connecting'
  if (tunnelStore.connected) return 'connected'
  return 'disconnected'
})

// Count running instances
const runningInstanceCount = computed(() => {
  let count = 0
  for (const status of chromeStore.instanceStatuses.values()) {
    if (status.running) count++
  }
  return count
})

function goToInstances() {
  router.push('/instances')
}

function goToServer() {
  router.push('/server')
}
</script>

<template>
  <div class="page">
    <header class="header">
      <span class="header-title">CDP Bridge</span>
      <button class="btn btn-ghost btn-sm" @click="openSettings">
        <svg class="w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z" />
        </svg>
      </button>
    </header>

    <main class="page-content">
      <!-- Status Overview -->
      <section class="section">
        <div class="grid grid-cols-2 gap-3">
          <!-- Chrome Status Card -->
          <div class="card cursor-pointer" @click="goToInstances">
            <div class="flex items-center gap-2 mb-2">
              <span
                class="status-dot"
                :class="{
                  'status-dot-running': chromeStatus === 'running',
                  'status-dot-stopped': chromeStatus === 'stopped',
                  'status-dot-error': chromeStatus === 'error',
                  'status-dot-connecting': chromeStatus === 'connecting'
                }"
              />
              <span class="text-sm font-medium">Chrome</span>
            </div>
            <div class="text-xs" style="color: var(--text-secondary)">
              <template v-if="chromeStatus === 'running'">
                {{ runningInstanceCount }} 个实例运行中
              </template>
              <template v-else-if="chromeStatus === 'connecting'">
                连接中...
              </template>
              <template v-else-if="chromeStatus === 'error'">
                {{ chromeStore.error }}
              </template>
              <template v-else>
                未运行
              </template>
            </div>
          </div>

          <!-- Server Status Card -->
          <div class="card cursor-pointer" @click="goToServer">
            <div class="flex items-center gap-2 mb-2">
              <span
                class="status-dot"
                :class="{
                  'status-dot-running': serverStatus === 'connected',
                  'status-dot-stopped': serverStatus === 'disconnected',
                  'status-dot-error': serverStatus === 'error',
                  'status-dot-connecting': serverStatus === 'connecting'
                }"
              />
              <span class="text-sm font-medium">服务器</span>
            </div>
            <div class="text-xs" style="color: var(--text-secondary)">
              <template v-if="serverStatus === 'connected'">
                延迟: {{ tunnelStore.latency ?? '-' }}ms
              </template>
              <template v-else-if="serverStatus === 'connecting'">
                连接中...
              </template>
              <template v-else-if="serverStatus === 'error'">
                {{ tunnelStore.error }}
              </template>
              <template v-else>
                未连接
              </template>
            </div>
          </div>
        </div>
      </section>

    </main>
  </div>
</template>
