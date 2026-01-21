<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { useTunnelStore } from '../stores/tunnel'
import { useConfigStore } from '../stores/config'
import { useTauri } from '../composables/useTauri'

const tunnelStore = useTunnelStore()
const configStore = useConfigStore()
const tauri = useTauri()

// 本地编辑状态
const serverUrl = ref('')
const authKey = ref('')
const clientName = ref('')

// 已保存的值（用于比较）
const savedServerUrl = ref('')
const savedAuthKey = ref('')
const savedClientName = ref('')

const testing = ref(false)
const testResult = ref<{ success: boolean; latency_ms?: number; error?: string } | null>(null)

onMounted(async () => {
  await configStore.load()
  loadFromStore()
})

function loadFromStore() {
  serverUrl.value = configStore.config.serverUrl || ''
  authKey.value = configStore.config.authKey || ''
  clientName.value = configStore.config.clientName || ''
  savedServerUrl.value = serverUrl.value
  savedAuthKey.value = authKey.value
  savedClientName.value = clientName.value
}

// 是否有未保存的修改
const hasChanges = computed(() => {
  return serverUrl.value !== savedServerUrl.value ||
         authKey.value !== savedAuthKey.value ||
         clientName.value !== savedClientName.value
})

// 保存当前输入到 store
async function saveToStore() {
  configStore.config.serverUrl = serverUrl.value
  configStore.config.authKey = authKey.value
  configStore.config.clientName = clientName.value
  await configStore.save()
  savedServerUrl.value = serverUrl.value
  savedAuthKey.value = authKey.value
  savedClientName.value = clientName.value
}

// 状态计算
const isConnected = computed(() => tunnelStore.connected)
const isReconnecting = computed(() => tunnelStore.reconnecting)
const isLoading = computed(() => tunnelStore.loading)

const statusType = computed(() => {
  if (tunnelStore.error) return 'error'
  if (tunnelStore.reconnecting) return 'reconnecting'
  if (tunnelStore.loading) return 'connecting'
  if (tunnelStore.connected) return 'connected'
  return 'disconnected'
})

const statusLabel = computed(() => {
  switch (statusType.value) {
    case 'connected': return '已连接'
    case 'connecting': return '连接中'
    case 'reconnecting': return `重连中(${tunnelStore.reconnectAttempts})`
    case 'error': return '失败'
    default: return '未连接'
  }
})

const displayHost = computed(() => {
  const url = serverUrl.value
  if (!url) return ''
  try {
    return new URL(url).host
  } catch {
    return url.slice(0, 20)
  }
})

const canOperate = computed(() => serverUrl.value && authKey.value)

// 连接 - 使用当前输入值，成功后保存
async function connect() {
  if (!canOperate.value || isLoading.value) return
  testResult.value = null
  await tunnelStore.connect(serverUrl.value, authKey.value)
  if (tunnelStore.connected) {
    await saveToStore()
  }
}

async function disconnect() {
  await tunnelStore.disconnect()
}

// 测试连接 - 使用当前输入值，不保存
async function testConnection() {
  if (!canOperate.value || testing.value) return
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

async function saveConfig() {
  await saveToStore()
}

function onInput() {
  testResult.value = null
}
</script>

<template>
  <div class="page server-page">
    <header class="header">
      <span class="header-title">服务器连接</span>
    </header>

    <main class="page-content">
      <div class="server-card">
        <!-- 状态区域 -->
        <div class="status-section" :class="`status-section--${statusType}`">
          <div class="status-row">
            <div class="status-indicator">
              <span class="status-dot" :class="`dot--${statusType}`" />
              <span class="status-label">{{ statusLabel }}</span>
            </div>
            <div v-if="isConnected" class="status-meta">
              <span class="meta-host">{{ displayHost }}</span>
              <span v-if="tunnelStore.latency" class="meta-ping">{{ tunnelStore.latency }}ms</span>
            </div>
          </div>

          <!-- 连接操作按钮 -->
          <div class="status-action">
            <button
              v-if="isConnected || isReconnecting"
              class="btn-status btn-disconnect"
              :disabled="isLoading"
              @click="disconnect"
            >
              {{ isReconnecting ? '取消重连' : '断开连接' }}
            </button>
            <button
              v-else
              class="btn-status btn-connect"
              :disabled="isLoading || !canOperate"
              @click="connect"
            >
              {{ isLoading ? '连接中...' : '连接服务器' }}
            </button>
          </div>

          <!-- 错误信息 -->
          <div v-if="tunnelStore.error" class="status-error">
            {{ tunnelStore.error }}
          </div>
        </div>

        <!-- 分隔线 -->
        <div class="divider" />

        <!-- 配置区域 -->
        <div class="config-section">
          <div class="field">
            <label class="field-label">服务器地址</label>
            <input
              v-model="serverUrl"
              type="text"
              class="field-input"
              placeholder="ws://example.com/api/tunnel/ws"
              @input="onInput"
            />
          </div>

          <div class="field">
            <label class="field-label">认证密钥</label>
            <input
              v-model="authKey"
              type="password"
              class="field-input"
              placeholder="输入认证密钥"
              @input="onInput"
            />
          </div>

          <div class="field">
            <label class="field-label">客户端名称</label>
            <input
              v-model="clientName"
              type="text"
              class="field-input"
              placeholder="我的电脑"
              @input="onInput"
            />
          </div>

          <!-- 配置操作 -->
          <div class="config-actions">
            <button
              class="btn-config"
              :class="{ 'btn-config--loading': testing }"
              :disabled="testing || !canOperate"
              @click="testConnection"
            >
              <span v-if="testing" class="spinner" />
              {{ testing ? '测试中' : '测试连接' }}
            </button>
            <button
              v-if="hasChanges"
              class="btn-config btn-config--primary"
              @click="saveConfig"
            >
              保存配置
            </button>
          </div>

          <!-- 测试结果 -->
          <div
            v-if="testResult"
            class="test-result"
            :class="testResult.success ? 'test-result--success' : 'test-result--error'"
          >
            <span class="result-icon">{{ testResult.success ? '✓' : '✗' }}</span>
            <span class="result-text">
              {{ testResult.success ? '连接成功' : (testResult.error || '连接失败') }}
              <template v-if="testResult.success && testResult.latency_ms">
                · {{ testResult.latency_ms }}ms
              </template>
            </span>
          </div>
        </div>
      </div>
    </main>
  </div>
</template>

<style scoped>
.server-page .page-content {
  padding: 16px;
}

/* 主卡片 */
.server-card {
  background: var(--bg-card);
  border: 1px solid var(--border-color);
  border-radius: 16px;
  overflow: hidden;
}

/* ========== 状态区域 ========== */
.status-section {
  padding: 20px;
  background: linear-gradient(135deg, var(--bg-elevated) 0%, var(--bg-card) 100%);
}

.status-section--connected {
  background: linear-gradient(135deg, rgba(34, 197, 94, 0.08) 0%, var(--bg-card) 100%);
}

.status-section--error {
  background: linear-gradient(135deg, rgba(239, 68, 68, 0.08) 0%, var(--bg-card) 100%);
}

.status-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.status-indicator {
  display: flex;
  align-items: center;
  gap: 10px;
}

.status-dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  flex-shrink: 0;
}

.dot--connected {
  background: #22c55e;
  box-shadow: 0 0 8px rgba(34, 197, 94, 0.6);
}

.dot--connecting,
.dot--reconnecting {
  background: #f59e0b;
  animation: pulse 1.5s ease-in-out infinite;
}

.dot--error {
  background: #ef4444;
}

.dot--disconnected {
  background: #6b7280;
}

.status-label {
  font-size: 1rem;
  font-weight: 600;
  color: var(--text-primary);
}

.status-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 0.75rem;
  color: var(--text-muted);
}

.meta-host {
  max-width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.meta-ping {
  padding: 2px 6px;
  background: rgba(34, 197, 94, 0.15);
  color: #22c55e;
  border-radius: 4px;
  font-weight: 500;
}

.status-action {
  margin-top: 16px;
}

.btn-status {
  width: 100%;
  height: 44px;
  border: none;
  border-radius: 10px;
  font-size: 0.9375rem;
  font-weight: 600;
  cursor: pointer;
  transition: all 0.2s ease;
}

.btn-connect {
  background: var(--primary);
  color: white;
}

.btn-connect:hover:not(:disabled) {
  background: var(--primary-hover);
}

.btn-connect:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.btn-disconnect {
  background: var(--bg-elevated);
  color: var(--text-secondary);
  border: 1px solid var(--border-color);
}

.btn-disconnect:hover:not(:disabled) {
  background: var(--bg-card);
  color: var(--text-primary);
}

.status-error {
  margin-top: 12px;
  padding: 10px 12px;
  background: rgba(239, 68, 68, 0.1);
  border-radius: 8px;
  font-size: 0.8125rem;
  color: #ef4444;
  line-height: 1.4;
}

/* ========== 分隔线 ========== */
.divider {
  height: 1px;
  background: var(--border-color);
  margin: 0 20px;
}

/* ========== 配置区域 ========== */
.config-section {
  padding: 20px;
}

.field {
  margin-bottom: 16px;
}

.field:last-of-type {
  margin-bottom: 20px;
}

.field-label {
  display: block;
  font-size: 0.8125rem;
  font-weight: 500;
  color: var(--text-secondary);
  margin-bottom: 6px;
}

.field-input {
  width: 100%;
  height: 44px;
  padding: 0 14px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-color);
  border-radius: 10px;
  font-size: 0.9375rem;
  color: var(--text-primary);
  transition: border-color 0.2s, box-shadow 0.2s;
}

.field-input::placeholder {
  color: var(--text-muted);
}

.field-input:focus {
  outline: none;
  border-color: var(--primary);
  box-shadow: 0 0 0 3px rgba(59, 130, 246, 0.1);
}

/* ========== 配置操作按钮 ========== */
.config-actions {
  display: flex;
  gap: 10px;
}

.btn-config {
  flex: 1;
  height: 40px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  border: 1px solid var(--border-color);
  border-radius: 8px;
  background: var(--bg-elevated);
  color: var(--text-secondary);
  font-size: 0.875rem;
  font-weight: 500;
  cursor: pointer;
  transition: all 0.2s ease;
}

.btn-config:hover:not(:disabled) {
  background: var(--bg-card);
  border-color: var(--text-muted);
  color: var(--text-primary);
}

.btn-config:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.btn-config--primary {
  background: var(--primary);
  border-color: var(--primary);
  color: white;
}

.btn-config--primary:hover:not(:disabled) {
  background: var(--primary-hover);
  border-color: var(--primary-hover);
  color: white;
}

.btn-config--loading {
  pointer-events: none;
}

/* ========== 测试结果 ========== */
.test-result {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
  padding: 10px 12px;
  border-radius: 8px;
  font-size: 0.8125rem;
}

.test-result--success {
  background: rgba(34, 197, 94, 0.1);
  color: #22c55e;
}

.test-result--error {
  background: rgba(239, 68, 68, 0.1);
  color: #ef4444;
}

.result-icon {
  font-weight: 600;
}

/* ========== 动画 ========== */
@keyframes pulse {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.4; }
}

.spinner {
  width: 14px;
  height: 14px;
  border: 2px solid currentColor;
  border-top-color: transparent;
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}
</style>
