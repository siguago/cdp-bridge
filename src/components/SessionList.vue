<script setup lang="ts">
import { computed, ref, onMounted, onUnmounted } from 'vue'
import { useTunnelStore } from '@/stores/tunnel'

const tunnelStore = useTunnelStore()
const sessions = computed(() => tunnelStore.sessions || [])

// For live duration updates
const now = ref(Date.now())
let timer: ReturnType<typeof setInterval> | null = null

onMounted(() => {
  // Update every second for live duration display
  timer = setInterval(() => {
    now.value = Date.now()
  }, 1000)
})

onUnmounted(() => {
  if (timer) {
    clearInterval(timer)
  }
})

function formatTime(timestamp: number): string {
  const date = new Date(timestamp)
  return date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' })
}

function formatDuration(attachedAt: number): string {
  const seconds = Math.floor((now.value - attachedAt) / 1000)
  if (seconds < 60) return `${seconds}秒`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes}分钟`
  const hours = Math.floor(minutes / 60)
  return `${hours}小时${minutes % 60}分钟`
}

function formatUrl(url: string): string {
  try {
    const urlObj = new URL(url)
    return urlObj.hostname + (urlObj.pathname !== '/' ? urlObj.pathname : '')
  } catch {
    return url || '未知地址'
  }
}
</script>

<template>
  <div class="space-y-2">
    <div
      v-for="session in sessions"
      :key="session.id"
      class="list-item"
      style="cursor: default;"
    >
      <!-- Status indicator -->
      <span class="status-dot status-dot-running flex-shrink-0" />

      <!-- Content -->
      <div class="flex-1 min-w-0">
        <div class="text-sm font-medium truncate">
          {{ session.targetTitle || '未知页面' }}
        </div>
        <div class="text-xs truncate mt-0.5" style="color: var(--text-secondary)">
          {{ formatUrl(session.targetUrl) }}
        </div>
        <div class="flex items-center gap-3 mt-0.5 text-xs" style="color: var(--text-muted)">
          <span>{{ formatTime(session.attachedAt) }}</span>
          <span>{{ formatDuration(session.attachedAt) }}</span>
        </div>
      </div>

      <!-- Active badge -->
      <span class="badge badge-success flex-shrink-0">控制中</span>
    </div>
  </div>
</template>
