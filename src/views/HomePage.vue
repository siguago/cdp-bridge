<script setup lang="ts">
import { computed, inject } from 'vue'
import { useRouter } from 'vue-router'
import { useChromeStore } from '../stores/chrome'
import { useTunnelStore } from '../stores/tunnel'
import SessionList from '../components/SessionList.vue'

const router = useRouter()
const chromeStore = useChromeStore()
const tunnelStore = useTunnelStore()

const openSettings = inject<() => void>('openSettings', () => {})

const chromeStatus = computed(() => {
  if (chromeStore.error) return 'error'
  if (chromeStore.loading) return 'connecting'
  if (chromeStore.activeStatus?.running) return 'running'
  return 'stopped'
})

const serverStatus = computed(() => {
  if (tunnelStore.error) return 'error'
  if (tunnelStore.loading) return 'connecting'
  if (tunnelStore.connected) return 'connected'
  return 'disconnected'
})

const controlSessions = computed(() => tunnelStore.sessions || [])

async function toggleChrome() {
  if (chromeStore.activeStatus?.running) {
    await chromeStore.stop()
  } else {
    await chromeStore.start()
  }
}

async function toggleServer() {
  if (tunnelStore.connected) {
    await tunnelStore.disconnect()
  } else {
    router.push('/server')
  }
}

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
                {{ chromeStore.activeInstance?.name || '运行中' }}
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

      <!-- Quick Actions -->
      <section class="section">
        <h3 class="section-title">快捷操作</h3>
        <div class="grid grid-cols-2 gap-3">
          <button
            class="btn"
            :class="chromeStatus === 'running' ? 'btn-secondary' : 'btn-primary'"
            :disabled="chromeStore.loading"
            @click="toggleChrome"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <template v-if="chromeStatus === 'running'">
                <rect x="6" y="4" width="4" height="16" />
                <rect x="14" y="4" width="4" height="16" />
              </template>
              <template v-else>
                <polygon points="5 3 19 12 5 21 5 3" />
              </template>
            </svg>
            {{ chromeStatus === 'running' ? '停止' : '启动' }}
          </button>

          <button
            class="btn"
            :class="serverStatus === 'connected' ? 'btn-secondary' : 'btn-primary'"
            :disabled="tunnelStore.loading"
            @click="toggleServer"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <template v-if="serverStatus === 'connected'">
                <line x1="18" y1="6" x2="6" y2="18" />
                <line x1="6" y1="6" x2="18" y2="18" />
              </template>
              <template v-else>
                <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
                <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
              </template>
            </svg>
            {{ serverStatus === 'connected' ? '断开' : '连接' }}
          </button>
        </div>
      </section>

      <!-- Control Sessions -->
      <section class="section">
        <h3 class="section-title">控制会话 ({{ controlSessions.length }})</h3>
        <div v-if="controlSessions.length > 0" class="space-y-2">
          <SessionList />
        </div>
        <div v-else class="empty-state" style="padding: 2rem 0;">
          <svg class="w-10 h-10 mb-2 opacity-30" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <rect x="2" y="3" width="20" height="14" rx="2" ry="2" />
            <line x1="8" y1="21" x2="16" y2="21" />
            <line x1="12" y1="17" x2="12" y2="21" />
          </svg>
          <span class="text-sm" style="color: var(--text-muted)">暂无控制会话</span>
        </div>
      </section>
    </main>
  </div>
</template>
