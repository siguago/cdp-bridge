<script setup lang="ts">
import { ref, computed, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useChromeStore } from '../stores/chrome'
import TabItem from '../components/instances/TabItem.vue'

const route = useRoute()
const router = useRouter()
const chromeStore = useChromeStore()

const loading = ref(false)
const deleting = ref(false)
const errorMessage = ref<string | null>(null)

const instanceId = computed(() => route.params.id as string)

const instance = computed(() =>
  chromeStore.instances.find(i => i.id === instanceId.value)
)

const status = computed(() =>
  chromeStore.instanceStatuses.get(instanceId.value)
)

const isRunning = computed(() => status.value?.running ?? false)
const isActive = computed(() => chromeStore.activeInstanceId === instanceId.value)

const targets = computed(() => status.value?.targets ?? [])

function goBack() {
  router.push('/instances')
}

async function toggleInstance() {
  if (!instance.value) return
  loading.value = true
  errorMessage.value = null
  try {
    if (isRunning.value) {
      await chromeStore.stopInstance(instanceId.value)
    } else {
      await chromeStore.startInstance(instanceId.value)
    }
  } catch (err) {
    const errStr = String(err)
    // 解析端口占用错误
    if (errStr.includes('Port') && errStr.includes('already in use')) {
      errorMessage.value = `端口 ${instance.value.port} 已被占用`
    } else if (errStr.includes('timeout')) {
      errorMessage.value = 'Chrome 启动超时'
    } else {
      errorMessage.value = errStr
    }
    // 5秒后自动清除错误
    setTimeout(() => {
      errorMessage.value = null
    }, 5000)
  } finally {
    loading.value = false
  }
}

async function setActive() {
  if (!instance.value) return
  await chromeStore.setActiveInstance(instanceId.value)
}

async function toggleAutoStart() {
  if (!instance.value) return
  await chromeStore.toggleAutoStart(instanceId.value)
}

async function deleteInstance() {
  if (!instance.value) return
  if (!confirm('确定要删除此实例吗？')) return

  deleting.value = true
  try {
    await chromeStore.deleteInstance(instanceId.value)
    router.push('/instances')
  } finally {
    deleting.value = false
  }
}

onMounted(() => {
  if (!instance.value) {
    router.push('/instances')
  }
})

watch(instanceId, (newId) => {
  if (!newId) {
    router.push('/instances')
  }
})
</script>

<template>
  <div class="page">
    <header class="header">
      <button class="btn btn-ghost btn-sm" style="margin-left: -8px;" @click="goBack">
        <svg class="w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <polyline points="15 18 9 12 15 6" />
        </svg>
      </button>
      <span class="header-title">{{ instance?.name || '实例详情' }}</span>
      <div style="width: 36px;" />
    </header>

    <main class="page-content" v-if="instance">
      <!-- Basic Info -->
      <section class="section">
        <div class="card">
          <div class="flex items-center gap-3 mb-4">
            <span
              class="status-dot"
              :class="isRunning ? 'status-dot-running' : 'status-dot-stopped'"
            />
            <span class="font-medium">{{ isRunning ? '运行中' : '已停止' }}</span>
            <span v-if="isActive" class="badge badge-info">当前</span>
          </div>

          <div class="space-y-2 text-sm" style="color: var(--text-secondary)">
            <div class="flex justify-between">
              <span>端口</span>
              <span style="color: var(--text-primary)">{{ instance.port }}</span>
            </div>
            <div class="flex justify-between">
              <span>数据目录</span>
              <span
                class="truncate max-w-[180px]"
                style="color: var(--text-primary)"
                :title="instance.userDataDir"
              >
                {{ instance.userDataDir }}
              </span>
            </div>
            <div v-if="isRunning" class="flex justify-between">
              <span>标签页</span>
              <span style="color: var(--text-primary)">{{ targets.length }}</span>
            </div>
          </div>
        </div>
      </section>

      <!-- Settings -->
      <section class="section">
        <h3 class="section-title">设置</h3>
        <div class="card space-y-3">
          <!-- Auto Start -->
          <div class="flex items-center justify-between">
            <span class="text-sm">应用启动时自动开启</span>
            <button
              class="switch"
              :data-checked="instance.autoStart"
              @click="toggleAutoStart"
            >
              <span class="switch-thumb" />
            </button>
          </div>

          <!-- Set as Active -->
          <div class="flex items-center justify-between">
            <span class="text-sm">设为当前实例</span>
            <button
              class="switch"
              :data-checked="isActive"
              :disabled="isActive"
              @click="setActive"
            >
              <span class="switch-thumb" />
            </button>
          </div>
        </div>
      </section>

      <!-- Open Tabs -->
      <section v-if="isRunning && targets.length > 0" class="section">
        <h3 class="section-title">打开的标签页 ({{ targets.length }})</h3>
        <div class="space-y-2">
          <TabItem
            v-for="target in targets"
            :key="target.id"
            :target="target"
          />
        </div>
      </section>

      <!-- Actions -->
      <section class="section" style="margin-top: auto; padding-top: 1rem;">
        <!-- Error Message -->
        <div
          v-if="errorMessage"
          class="mb-3 p-3 rounded-lg text-sm"
          style="background: var(--danger-bg, rgba(239, 68, 68, 0.1)); color: var(--danger, #ef4444);"
        >
          {{ errorMessage }}
        </div>
        <div class="space-y-2">
          <button
            class="btn w-full"
            :class="isRunning ? 'btn-secondary' : 'btn-primary'"
            :disabled="loading"
            @click="toggleInstance"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <template v-if="isRunning">
                <rect x="6" y="4" width="4" height="16" />
                <rect x="14" y="4" width="4" height="16" />
              </template>
              <template v-else>
                <polygon points="5 3 19 12 5 21 5 3" />
              </template>
            </svg>
            {{ loading ? '处理中...' : (isRunning ? '停止实例' : '启动实例') }}
          </button>

          <button
            class="btn btn-danger w-full"
            :disabled="deleting || isRunning"
            @click="deleteInstance"
          >
            <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <polyline points="3 6 5 6 21 6" />
              <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
            </svg>
            {{ deleting ? '删除中...' : '删除实例' }}
          </button>
          <p v-if="isRunning" class="text-xs text-center" style="color: var(--text-muted)">
            请先停止实例再删除
          </p>
        </div>
      </section>
    </main>
  </div>
</template>
