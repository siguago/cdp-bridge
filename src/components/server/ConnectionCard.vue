<script setup lang="ts">
import { computed } from 'vue'

type ConnectionStatus = 'connected' | 'disconnected' | 'connecting' | 'reconnecting' | 'error'

const props = defineProps<{
  status: ConnectionStatus
  serverUrl?: string
  latency?: number | null
  clientId?: string | null
  error?: string | null
  reconnectAttempts?: number
  nextRetryMs?: number
}>()

const statusConfig = computed(() => {
  switch (props.status) {
    case 'connected':
      return {
        label: '已连接',
        color: 'var(--status-running)',
        bgColor: 'rgba(34, 197, 94, 0.1)'
      }
    case 'connecting':
      return {
        label: '连接中',
        color: 'var(--status-connecting)',
        bgColor: 'rgba(245, 158, 11, 0.1)'
      }
    case 'reconnecting':
      return {
        label: '重连中',
        color: 'var(--status-connecting)',
        bgColor: 'rgba(245, 158, 11, 0.1)'
      }
    case 'error':
      return {
        label: '错误',
        color: 'var(--status-error)',
        bgColor: 'rgba(239, 68, 68, 0.1)'
      }
    default:
      return {
        label: '未连接',
        color: 'var(--status-stopped)',
        bgColor: 'var(--bg-elevated)'
      }
  }
})

const displayUrl = computed(() => {
  if (!props.serverUrl) return '-'
  try {
    const url = new URL(props.serverUrl)
    return url.host
  } catch {
    return props.serverUrl
  }
})
</script>

<template>
  <div class="card">
    <!-- Large Status Display -->
    <div class="flex flex-col items-center py-6">
      <!-- Status Icon Circle -->
      <div
        class="w-20 h-20 rounded-full flex items-center justify-center mb-4"
        :style="{ background: statusConfig.bgColor }"
      >
        <!-- Connected Icon -->
        <svg
          v-if="status === 'connected'"
          class="w-10 h-10"
          :style="{ color: statusConfig.color }"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
        >
          <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
          <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
        </svg>

        <!-- Connecting Icon (animated) -->
        <svg
          v-else-if="status === 'connecting' || status === 'reconnecting'"
          class="w-10 h-10 animate-spin"
          :style="{ color: statusConfig.color }"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
        >
          <circle cx="12" cy="12" r="10" stroke-opacity="0.25" />
          <path d="M12 2a10 10 0 0 1 10 10" />
        </svg>

        <!-- Error Icon -->
        <svg
          v-else-if="status === 'error'"
          class="w-10 h-10"
          :style="{ color: statusConfig.color }"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
        >
          <circle cx="12" cy="12" r="10" />
          <line x1="12" y1="8" x2="12" y2="12" />
          <line x1="12" y1="16" x2="12.01" y2="16" />
        </svg>

        <!-- Disconnected Icon -->
        <svg
          v-else
          class="w-10 h-10"
          :style="{ color: statusConfig.color }"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
        >
          <line x1="16.88" y1="3.549" x2="7.12" y2="20.451" />
          <path d="M4.93 4.93a10 10 0 0 0 9.18 16.61" />
          <path d="M14.12 2.45a10 10 0 0 1 4.95 16.62" />
        </svg>
      </div>

      <!-- Status Label -->
      <div
        class="text-lg font-semibold mb-1"
        :style="{ color: statusConfig.color }"
      >
        {{ statusConfig.label }}
      </div>

      <!-- Server URL -->
      <div class="text-sm" style="color: var(--text-secondary)">
        {{ displayUrl }}
      </div>

      <!-- Additional Info -->
      <div v-if="status === 'connected'" class="flex items-center gap-4 mt-3 text-sm" style="color: var(--text-muted)">
        <div v-if="latency != null">
          延迟: <span style="color: var(--text-secondary)">{{ latency }}ms</span>
        </div>
        <div v-if="clientId">
          ID: <span style="color: var(--text-secondary)">{{ clientId.slice(0, 8) }}</span>
        </div>
      </div>

      <!-- Reconnecting Info -->
      <div v-if="status === 'reconnecting'" class="flex flex-col items-center gap-1 mt-3 text-sm" style="color: var(--text-muted)">
        <div>
          重试次数: <span style="color: var(--text-secondary)">{{ reconnectAttempts }}</span>
        </div>
        <div v-if="nextRetryMs && nextRetryMs > 0">
          下次重试: <span style="color: var(--text-secondary)">{{ (nextRetryMs / 1000).toFixed(0) }}s</span>
        </div>
      </div>

      <!-- Error Message -->
      <div v-if="status === 'error' && error" class="mt-3 text-sm text-center" style="color: var(--status-error)">
        {{ error }}
      </div>
    </div>
  </div>
</template>
