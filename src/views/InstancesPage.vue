<script setup lang="ts">
import { ref, computed } from 'vue'
import { useRouter } from 'vue-router'
import { useChromeStore } from '../stores/chrome'
import InstanceCard from '../components/instances/InstanceCard.vue'
import InstanceForm from '../components/instances/InstanceForm.vue'

const router = useRouter()
const chromeStore = useChromeStore()

const showForm = ref(false)
const editingInstance = ref<string | null>(null)

const instances = computed(() => chromeStore.instances)

function openCreateForm() {
  editingInstance.value = null
  showForm.value = true
}

function openEditForm(id: string) {
  editingInstance.value = id
  showForm.value = true
}

function closeForm() {
  showForm.value = false
  editingInstance.value = null
}

function viewDetail(id: string) {
  router.push(`/instances/${id}`)
}

async function handleFormSave() {
  closeForm()
  await chromeStore.refresh()
}
</script>

<template>
  <div class="page">
    <header class="header">
      <span class="header-title">Chrome 实例</span>
      <button class="btn btn-ghost btn-sm" @click="openCreateForm">
        <svg class="w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <line x1="12" y1="5" x2="12" y2="19" />
          <line x1="5" y1="12" x2="19" y2="12" />
        </svg>
      </button>
    </header>

    <main class="page-content">
      <div v-if="instances.length > 0" class="space-y-3">
        <InstanceCard
          v-for="instance in instances"
          :key="instance.id"
          :instance="instance"
          @click="viewDetail(instance.id)"
          @edit="openEditForm(instance.id)"
        />
      </div>

      <div v-else class="empty-state">
        <svg class="empty-state-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
          <circle cx="12" cy="12" r="10" />
          <circle cx="12" cy="12" r="4" />
          <line x1="21.17" y1="8" x2="12" y2="8" />
          <line x1="3.95" y1="6.06" x2="8.54" y2="14" />
          <line x1="10.88" y1="21.94" x2="15.46" y2="14" />
        </svg>
        <p class="empty-state-title">暂无实例</p>
        <p class="empty-state-description">点击右上角 + 创建新实例</p>
      </div>
    </main>

    <!-- Instance Form Modal -->
    <InstanceForm
      v-if="showForm"
      :instance-id="editingInstance"
      @close="closeForm"
      @save="handleFormSave"
    />
  </div>
</template>
