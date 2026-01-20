<script setup lang="ts">
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'

const route = useRoute()
const router = useRouter()

interface Tab {
  name: string
  path: string
  label: string
  icon: 'home' | 'instances' | 'server'
}

const tabs: Tab[] = [
  { name: 'home', path: '/', label: '首页', icon: 'home' },
  { name: 'instances', path: '/instances', label: '实例', icon: 'instances' },
  { name: 'server', path: '/server', label: '服务器', icon: 'server' }
]

const activeTab = computed(() => {
  if (route.path.startsWith('/instances')) return 'instances'
  if (route.path === '/server') return 'server'
  return 'home'
})

function navigate(tab: Tab) {
  router.push(tab.path)
}
</script>

<template>
  <nav class="tab-bar">
    <button
      v-for="tab in tabs"
      :key="tab.name"
      class="tab-item"
      :class="{ active: activeTab === tab.name }"
      @click="navigate(tab)"
    >
      <!-- Home Icon -->
      <svg v-if="tab.icon === 'home'" class="tab-item-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
        <polyline points="9 22 9 12 15 12 15 22" />
      </svg>

      <!-- Instances Icon (Chrome/Browser) -->
      <svg v-if="tab.icon === 'instances'" class="tab-item-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <circle cx="12" cy="12" r="10" />
        <circle cx="12" cy="12" r="4" />
        <line x1="21.17" y1="8" x2="12" y2="8" />
        <line x1="3.95" y1="6.06" x2="8.54" y2="14" />
        <line x1="10.88" y1="21.94" x2="15.46" y2="14" />
      </svg>

      <!-- Server Icon -->
      <svg v-if="tab.icon === 'server'" class="tab-item-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        <rect x="2" y="2" width="20" height="8" rx="2" ry="2" />
        <rect x="2" y="14" width="20" height="8" rx="2" ry="2" />
        <line x1="6" y1="6" x2="6.01" y2="6" />
        <line x1="6" y1="18" x2="6.01" y2="18" />
      </svg>

      <span class="tab-item-label">{{ tab.label }}</span>
    </button>
  </nav>
</template>
