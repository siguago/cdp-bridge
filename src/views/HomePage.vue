<script setup lang="ts">
import { inject, computed } from 'vue'
import { useRouter } from 'vue-router'
import { useChromeStore } from '@/stores/chrome'
import { useTunnelStore } from '@/stores/tunnel'
import SystemStatusCard from '@/components/home/SystemStatusCard.vue'
import NavigationCard from '@/components/home/NavigationCard.vue'

const router = useRouter()
const chromeStore = useChromeStore()
const tunnelStore = useTunnelStore()

const openSettings = inject<() => void>('openSettings', () => {})

// Chrome 状态
const runningCount = computed(() => {
  let count = 0
  for (const status of chromeStore.instanceStatuses.values()) {
    if (status.running) count++
  }
  return count
})

const chromeStatus = computed<'running' | 'stopped' | 'error' | 'connecting'>(() => {
  if (chromeStore.error) return 'error'
  if (chromeStore.loading) return 'connecting'
  if (runningCount.value > 0) return 'running'
  return 'stopped'
})

const chromeSubtitle = computed(() => {
  if (chromeStore.instances.length === 0) return '暂无实例，点击创建'
  if (chromeStore.loading) return '加载中...'
  if (chromeStore.error) return chromeStore.error
  return `${runningCount.value}/${chromeStore.instances.length} 实例运行中`
})

// 服务器状态
const serverStatus = computed<'running' | 'stopped' | 'error' | 'connecting'>(() => {
  if (tunnelStore.error) return 'error'
  if (tunnelStore.loading || tunnelStore.reconnecting) return 'connecting'
  if (tunnelStore.connected) return 'running'
  return 'stopped'
})

const serverSubtitle = computed(() => {
  if (tunnelStore.loading) return '连接中...'
  if (tunnelStore.reconnecting) return `重连中 (第 ${tunnelStore.reconnectAttempts} 次)`
  if (tunnelStore.error) return tunnelStore.error
  if (tunnelStore.connected) {
    const latency = tunnelStore.latency ? `${tunnelStore.latency}ms` : ''
    const url = tunnelStore.serverUrl || ''
    // 截断长 URL
    const shortUrl = url.length > 25 ? url.substring(0, 22) + '...' : url
    return latency ? `${shortUrl} · ${latency}` : shortUrl
  }
  return '未连接'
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
      <!-- 系统状态卡片 -->
      <section class="section">
        <SystemStatusCard />
      </section>

      <!-- 导航入口 -->
      <section class="section">
        <div class="nav-section-title">快捷入口</div>
        <div class="nav-cards">
          <NavigationCard
            title="Chrome 实例"
            :subtitle="chromeSubtitle"
            :status="chromeStatus"
            @click="goToInstances"
          />
          <NavigationCard
            title="服务器连接"
            :subtitle="serverSubtitle"
            :status="serverStatus"
            @click="goToServer"
          />
        </div>
      </section>
    </main>
  </div>
</template>

<style scoped>
.nav-section-title {
  font-size: 0.75rem;
  font-weight: 500;
  color: var(--text-muted);
  text-transform: uppercase;
  letter-spacing: 0.05em;
  margin-bottom: 12px;
}

.nav-cards {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
</style>
