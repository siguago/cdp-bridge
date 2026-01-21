<script setup lang="ts">
import { computed, ref } from 'vue'
import { useChromeStore } from '@/stores/chrome'
import { useTunnelStore } from '@/stores/tunnel'
import { useConfigStore } from '@/stores/config'

interface Issue {
  id: string
  type: 'chrome' | 'server'
  message: string
  actionLabel: string
  action: () => Promise<void>
}

const chromeStore = useChromeStore()
const tunnelStore = useTunnelStore()
const configStore = useConfigStore()

const loadingActions = ref<Set<string>>(new Set())

// 计算未运行的实例
const stoppedInstances = computed(() => {
  return chromeStore.instances.filter(inst => {
    const status = chromeStore.instanceStatuses.get(inst.id)
    return !status?.running
  })
})

// 计算运行中的实例数
const runningCount = computed(() => {
  let count = 0
  for (const status of chromeStore.instanceStatuses.values()) {
    if (status.running) count++
  }
  return count
})

// 构建问题列表
const issues = computed<Issue[]>(() => {
  const list: Issue[] = []

  // Chrome 实例问题
  if (stoppedInstances.value.length > 0) {
    const count = stoppedInstances.value.length
    list.push({
      id: 'chrome-stopped',
      type: 'chrome',
      message: count === 1
        ? `实例 "${stoppedInstances.value[0].name}" 未运行`
        : `${count} 个实例未运行`,
      actionLabel: count === 1 ? '启动' : '全部启动',
      action: startStoppedInstances
    })
  }

  // Chrome 错误
  if (chromeStore.error) {
    list.push({
      id: 'chrome-error',
      type: 'chrome',
      message: chromeStore.error,
      actionLabel: '重试',
      action: async () => {
        await chromeStore.refresh()
      }
    })
  }

  // 服务器未连接
  if (!tunnelStore.connected && !tunnelStore.reconnecting) {
    list.push({
      id: 'server-disconnected',
      type: 'server',
      message: '服务器未连接',
      actionLabel: '连接',
      action: connectServer
    })
  }

  // 服务器正在重连
  if (tunnelStore.reconnecting) {
    list.push({
      id: 'server-reconnecting',
      type: 'server',
      message: `服务器重连中 (第 ${tunnelStore.reconnectAttempts} 次)`,
      actionLabel: '取消',
      action: async () => {
        await tunnelStore.disconnect()
      }
    })
  }

  // 服务器错误
  if (tunnelStore.error && !tunnelStore.reconnecting) {
    list.push({
      id: 'server-error',
      type: 'server',
      message: tunnelStore.error,
      actionLabel: '重试',
      action: connectServer
    })
  }

  return list
})

// 整体状态
const isHealthy = computed(() => issues.value.length === 0)

// 启动所有未运行的实例
async function startStoppedInstances() {
  for (const inst of stoppedInstances.value) {
    try {
      await chromeStore.startInstance(inst.id)
    } catch (e) {
      console.error(`Failed to start instance ${inst.name}:`, e)
    }
  }
}

// 连接服务器
async function connectServer() {
  if (!configStore.config?.serverUrl) {
    return
  }
  await tunnelStore.connect(
    configStore.config.serverUrl,
    configStore.config.authKey || ''
  )
}

// 执行操作
async function executeAction(issue: Issue) {
  loadingActions.value.add(issue.id)
  try {
    await issue.action()
  } finally {
    loadingActions.value.delete(issue.id)
  }
}

function isLoading(issueId: string) {
  return loadingActions.value.has(issueId)
}
</script>

<template>
  <div class="system-status-card" :class="{ 'status-healthy': isHealthy, 'status-warning': !isHealthy }">
    <!-- 健康状态 -->
    <div v-if="isHealthy" class="healthy-state">
      <div class="healthy-icon">
        <svg class="w-8 h-8" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M22 11.08V12a10 10 0 1 1-5.93-9.14" />
          <polyline points="22 4 12 14.01 9 11.01" />
        </svg>
      </div>
      <div class="healthy-text">
        <span class="healthy-title">系统正常</span>
        <span class="healthy-subtitle">
          {{ chromeStore.instances.length > 0 ? `${runningCount}/${chromeStore.instances.length} 实例运行中` : '暂无实例' }}
          <template v-if="tunnelStore.connected"> · 服务器已连接</template>
        </span>
      </div>
    </div>

    <!-- 问题列表 -->
    <div v-else class="issues-state">
      <div class="issues-header">
        <svg class="w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z" />
          <line x1="12" y1="9" x2="12" y2="13" />
          <line x1="12" y1="17" x2="12.01" y2="17" />
        </svg>
        <span>需要注意</span>
      </div>

      <div class="issues-list">
        <div
          v-for="issue in issues"
          :key="issue.id"
          class="issue-item"
        >
          <div class="issue-content">
            <span
              class="issue-dot"
              :class="{
                'issue-dot-chrome': issue.type === 'chrome',
                'issue-dot-server': issue.type === 'server'
              }"
            />
            <span class="issue-message">{{ issue.message }}</span>
          </div>
          <button
            class="btn btn-xs"
            :class="issue.id.includes('error') ? 'btn-secondary' : 'btn-primary'"
            :disabled="isLoading(issue.id)"
            @click="executeAction(issue)"
          >
            {{ isLoading(issue.id) ? '...' : issue.actionLabel }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.system-status-card {
  border-radius: 16px;
  padding: 20px;
  transition: all 0.3s ease;
}

.status-healthy {
  background: linear-gradient(135deg, rgba(34, 197, 94, 0.1) 0%, rgba(34, 197, 94, 0.05) 100%);
  border: 1px solid rgba(34, 197, 94, 0.2);
}

.status-warning {
  background: linear-gradient(135deg, rgba(245, 158, 11, 0.1) 0%, rgba(245, 158, 11, 0.05) 100%);
  border: 1px solid rgba(245, 158, 11, 0.2);
}

/* 健康状态 */
.healthy-state {
  display: flex;
  align-items: center;
  gap: 16px;
}

.healthy-icon {
  color: var(--status-running);
}

.healthy-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.healthy-title {
  font-size: 1rem;
  font-weight: 600;
  color: var(--text-primary);
}

.healthy-subtitle {
  font-size: 0.75rem;
  color: var(--text-secondary);
}

/* 问题状态 */
.issues-state {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.issues-header {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--status-connecting);
  font-weight: 600;
}

.issues-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.issue-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  background: var(--bg-card);
  border-radius: 10px;
}

.issue-content {
  display: flex;
  align-items: center;
  gap: 10px;
  flex: 1;
  min-width: 0;
}

.issue-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex-shrink: 0;
}

.issue-dot-chrome {
  background: var(--primary);
}

.issue-dot-server {
  background: var(--status-connecting);
}

.issue-message {
  font-size: 0.875rem;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
