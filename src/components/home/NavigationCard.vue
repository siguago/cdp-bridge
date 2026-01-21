<script setup lang="ts">
defineProps<{
  title: string
  subtitle?: string
  status?: 'running' | 'stopped' | 'error' | 'connecting'
}>()

defineEmits<{
  click: []
}>()
</script>

<template>
  <div class="nav-card" @click="$emit('click')">
    <div class="nav-card-content">
      <div class="nav-card-header">
        <span
          v-if="status"
          class="status-dot"
          :class="{
            'status-dot-running': status === 'running',
            'status-dot-stopped': status === 'stopped',
            'status-dot-error': status === 'error',
            'status-dot-connecting': status === 'connecting'
          }"
        />
        <span class="nav-card-title">{{ title }}</span>
      </div>
      <span v-if="subtitle" class="nav-card-subtitle">{{ subtitle }}</span>
    </div>

    <svg class="nav-card-arrow" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
      <polyline points="9 18 15 12 9 6" />
    </svg>
  </div>
</template>

<style scoped>
.nav-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 16px;
  background: var(--bg-card);
  border: 1px solid var(--border-color);
  border-radius: 12px;
  cursor: pointer;
  transition: all 0.2s ease;
}

.nav-card:hover {
  background: var(--bg-elevated);
  border-color: var(--border-light);
}

.nav-card:active {
  transform: scale(0.98);
}

.nav-card-content {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.nav-card-header {
  display: flex;
  align-items: center;
  gap: 10px;
}

.nav-card-title {
  font-size: 0.9375rem;
  font-weight: 600;
  color: var(--text-primary);
}

.nav-card-subtitle {
  font-size: 0.75rem;
  color: var(--text-secondary);
  padding-left: 20px;
}

.nav-card-arrow {
  width: 20px;
  height: 20px;
  color: var(--text-muted);
  flex-shrink: 0;
}
</style>
