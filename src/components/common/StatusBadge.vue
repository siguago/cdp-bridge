<script setup lang="ts">
import { computed } from 'vue'

type StatusType = 'running' | 'connected' | 'stopped' | 'disconnected' | 'error' | 'connecting'

const props = defineProps<{
  status: StatusType
  label?: string
}>()

const statusConfig = computed(() => {
  switch (props.status) {
    case 'running':
    case 'connected':
      return { class: 'badge-success', defaultLabel: '运行中' }
    case 'stopped':
    case 'disconnected':
      return { class: 'badge-muted', defaultLabel: '已停止' }
    case 'error':
      return { class: 'badge-error', defaultLabel: '错误' }
    case 'connecting':
      return { class: 'badge-warning', defaultLabel: '连接中' }
    default:
      return { class: 'badge-muted', defaultLabel: '未知' }
  }
})

const displayLabel = computed(() => props.label || statusConfig.value.defaultLabel)
</script>

<template>
  <span class="badge" :class="statusConfig.class">
    {{ displayLabel }}
  </span>
</template>
