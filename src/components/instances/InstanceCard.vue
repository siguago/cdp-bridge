<script setup lang="ts">
import { computed, ref } from 'vue'
import type { ChromeInstance } from '../../types'
import { useChromeStore } from '../../stores/chrome'

const props = defineProps<{
  instance: ChromeInstance
}>()

const emit = defineEmits<{
  click: []
  edit: []
}>()

const chromeStore = useChromeStore()
const errorMessage = ref<string | null>(null)
const loading = ref(false)

const status = computed(() =>
  chromeStore.instanceStatuses.get(props.instance.id)
)

const isRunning = computed(() => status.value?.running ?? false)
const isActive = computed(() => chromeStore.activeInstanceId === props.instance.id)
const tabCount = computed(() => status.value?.tabCount ?? 0)

async function toggleInstance(e: Event) {
  e.stopPropagation()
  errorMessage.value = null
  loading.value = true
  try {
    if (isRunning.value) {
      await chromeStore.stopInstance(props.instance.id)
    } else {
      await chromeStore.startInstance(props.instance.id)
    }
  } catch (err) {
    const errStr = String(err)
    // 解析端口占用错误
    if (errStr.includes('Port') && errStr.includes('already in use')) {
      errorMessage.value = `端口 ${props.instance.port} 已被占用`
    } else if (errStr.includes('timeout')) {
      errorMessage.value = 'Chrome 启动超时'
    } else {
      errorMessage.value = errStr
    }
    // 3秒后自动清除错误
    setTimeout(() => {
      errorMessage.value = null
    }, 3000)
  } finally {
    loading.value = false
  }
}

function handleEdit(e: Event) {
  e.stopPropagation()
  emit('edit')
}
</script>

<template>
  <div class="list-item" @click="$emit('click')">
    <!-- Status Indicator -->
    <span
      class="status-dot flex-shrink-0"
      :class="isRunning ? 'status-dot-running' : 'status-dot-stopped'"
    />

    <!-- Info -->
    <div class="flex-1 min-w-0">
      <div class="flex items-center gap-2">
        <span class="font-medium truncate">{{ instance.name }}</span>
        <span v-if="isActive" class="badge badge-info">当前</span>
        <span v-if="instance.isDefault" class="badge badge-muted">默认</span>
        <span v-if="instance.autoStart" class="badge badge-muted">自启</span>
      </div>
      <div class="text-xs mt-0.5" style="color: var(--text-muted)">
        端口: {{ instance.port }}
        <template v-if="isRunning">
          · {{ tabCount }} 标签页
        </template>
      </div>
      <div v-if="errorMessage" class="text-xs mt-1" style="color: var(--danger)">
        {{ errorMessage }}
      </div>
    </div>

    <!-- Actions -->
    <div class="flex items-center gap-2">
      <button
        class="btn btn-ghost btn-xs"
        @click="handleEdit"
      >
        <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" />
          <path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z" />
        </svg>
      </button>
      <button
        class="btn btn-xs"
        :class="isRunning ? 'btn-secondary' : 'btn-primary'"
        :disabled="loading"
        @click="toggleInstance"
      >
        {{ loading ? '...' : (isRunning ? '停止' : '启动') }}
      </button>
    </div>

    <!-- Chevron -->
    <svg class="w-4 h-4 flex-shrink-0" style="color: var(--text-muted)" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
      <polyline points="9 18 15 12 9 6" />
    </svg>
  </div>
</template>
