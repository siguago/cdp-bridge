<script setup lang="ts">
import { computed } from 'vue'
import type { ChromeTarget } from '../../types'

const props = defineProps<{
  target: ChromeTarget
}>()

const displayUrl = computed(() => {
  try {
    const url = new URL(props.target.url)
    return url.hostname + (url.pathname !== '/' ? url.pathname : '')
  } catch {
    return props.target.url || '-'
  }
})

const faviconUrl = computed(() => {
  try {
    const url = new URL(props.target.url)
    return `https://www.google.com/s2/favicons?domain=${url.hostname}&sz=32`
  } catch {
    return null
  }
})
</script>

<template>
  <div class="list-item" style="cursor: default;">
    <!-- Favicon or Default Icon -->
    <div class="w-5 h-5 flex-shrink-0 flex items-center justify-center">
      <img
        v-if="faviconUrl"
        :src="faviconUrl"
        class="w-4 h-4 rounded"
        @error="($event.target as HTMLImageElement).style.display = 'none'"
      />
      <svg
        v-else
        class="w-4 h-4"
        style="color: var(--text-muted)"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="2"
      >
        <circle cx="12" cy="12" r="10" />
        <line x1="2" y1="12" x2="22" y2="12" />
        <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z" />
      </svg>
    </div>

    <!-- Content -->
    <div class="flex-1 min-w-0">
      <div class="text-sm font-medium truncate">
        {{ target.title || '无标题' }}
      </div>
      <div class="text-xs truncate" style="color: var(--text-muted)">
        {{ displayUrl }}
      </div>
    </div>

    <!-- Type Badge -->
    <span
      v-if="target.type !== 'page'"
      class="badge badge-muted flex-shrink-0"
    >
      {{ target.type }}
    </span>
  </div>
</template>
