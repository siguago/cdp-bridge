<script setup lang="ts">
import { onMounted, onUnmounted } from 'vue'
import { RouterView } from 'vue-router'
import TabBar from './components/navigation/TabBar.vue'
import SettingsModal from './components/SettingsModal.vue'
import { useChromeStore } from './stores/chrome'
import { useTunnelStore } from './stores/tunnel'
import { useConfigStore } from './stores/config'
import { ref } from 'vue'

const chromeStore = useChromeStore()
const tunnelStore = useTunnelStore()
const configStore = useConfigStore()

const showSettings = ref(false)

let statusInterval: number | null = null

onMounted(async () => {
  // Load config
  await configStore.load()

  // Initialize status
  await chromeStore.refresh()
  await tunnelStore.fetchStatus()

  // Setup event listeners for Chrome status changes (e.g., crash/restart)
  await chromeStore.setupEventListeners()

  // Poll status every 3 seconds
  statusInterval = window.setInterval(async () => {
    await chromeStore.fetchAllStatuses()
    await tunnelStore.fetchStatus()
  }, 3000)
})

onUnmounted(() => {
  if (statusInterval) {
    clearInterval(statusInterval)
  }
  // Clean up event listeners
  tunnelStore.cleanup()
  chromeStore.cleanup()
})

// Expose settings modal control for pages
function openSettings() {
  showSettings.value = true
}

function closeSettings() {
  showSettings.value = false
}

// Provide settings control to child components
import { provide } from 'vue'
provide('openSettings', openSettings)
</script>

<template>
  <RouterView v-slot="{ Component }">
    <transition name="fade" mode="out-in">
      <component :is="Component" />
    </transition>
  </RouterView>

  <TabBar />

  <SettingsModal
    v-if="showSettings"
    @close="closeSettings"
  />
</template>
