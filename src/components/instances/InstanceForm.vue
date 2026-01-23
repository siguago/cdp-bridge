<script setup lang="ts">
import { ref, computed, onMounted } from 'vue';
import { open } from '@tauri-apps/plugin-dialog';
import { useChromeStore } from '../../stores/chrome';
import { useTauri, normalizePath } from '../../composables/useTauri';

const props = defineProps<{
  instanceId: string | null;
}>();

const emit = defineEmits<{
  close: [];
  save: [];
}>();

const chromeStore = useChromeStore();
const tauri = useTauri();

const name = ref('');
const port = ref(9222);
const userDataDir = ref('');
const autoStart = ref(false);
const loading = ref(false);
const error = ref('');
const baseDir = ref('');
const browsingDirectory = ref(false);
const browseError = ref('');

const isEdit = computed(() => !!props.instanceId);
const title = computed(() => (isEdit.value ? '编辑实例' : '创建实例'));

const instance = computed(() =>
  props.instanceId
    ? chromeStore.instances.find((i) => i.id === props.instanceId)
    : null,
);

onMounted(async () => {
  // Get the base directory for display
  try {
    baseDir.value = await tauri.getChromeProfilesBaseDir();
  } catch (e) {
    console.error('Failed to get base dir:', e);
  }

  if (instance.value) {
    name.value = instance.value.name;
    port.value = instance.value.port;
    userDataDir.value = instance.value.userDataDir;
    autoStart.value = instance.value.autoStart;
  } else {
    // 新实例的默认值
    const existingPorts = chromeStore.instances.map((i) => i.port);
    // 9222 经常在 Windows Hyper-V 的保留端口范围内 (如 9215-9314)，
    // 为了减少冲突，默认使用 19222 开始
    let newPort = 19222;
    while (existingPorts.includes(newPort)) {
      newPort++;
    }
    port.value = newPort;
    name.value = `Chrome ${chromeStore.instances.length + 1}`;
    userDataDir.value = ''; // Empty means auto-generate
  }
});

async function browseDirectory() {
  if (browsingDirectory.value) return;

  browsingDirectory.value = true;
  browseError.value = '';

  try {
    const selected = await open({
      directory: true,
      multiple: false,
      title: '选择 Chrome 用户数据目录',
    });
    if (selected && typeof selected === 'string') {
      userDataDir.value = selected;
    }
  } catch (e) {
    console.error('Failed to open directory picker:', e);
    browseError.value = '无法打开目录选择器，请直接在输入框中输入路径';
  } finally {
    browsingDirectory.value = false;
  }
}

async function handleSave() {
  error.value = '';

  if (!name.value.trim()) {
    error.value = '请输入实例名称';
    return;
  }

  if (port.value < 1024 || port.value > 65535) {
    error.value = '端口必须在 1024-65535 之间';
    return;
  }

  // Check for port conflict
  const conflictInstance = chromeStore.instances.find(
    (i) => i.port === port.value && i.id !== props.instanceId,
  );
  if (conflictInstance) {
    error.value = `端口 ${port.value} 已被 "${conflictInstance.name}" 使用`;
    return;
  }

  loading.value = true;
  try {
    if (isEdit.value && props.instanceId) {
      await chromeStore.updateInstance(
        props.instanceId,
        name.value.trim(),
        port.value,
        autoStart.value,
      );
    } else {
      // Pass userDataDir only if specified, otherwise undefined for auto-generate
      const customDir = userDataDir.value.trim() || undefined;
      await chromeStore.createInstance(
        name.value.trim(),
        port.value,
        customDir,
        autoStart.value,
      );
    }
    emit('save');
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    loading.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      class="fixed inset-0 z-50 flex items-center justify-center p-4"
      style="background: rgba(0, 0, 0, 0.6)"
    >
      <div class="card w-full max-w-sm" @click.stop>
        <!-- Header -->
        <div class="flex items-center justify-between mb-4">
          <h2 class="text-lg font-semibold">{{ title }}</h2>
          <button class="btn btn-ghost btn-xs" @click="$emit('close')">
            <svg
              class="w-5 h-5"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2"
            >
              <line x1="18" y1="6" x2="6" y2="18" />
              <line x1="6" y1="6" x2="18" y2="18" />
            </svg>
          </button>
        </div>

        <!-- Form -->
        <div class="space-y-4 max-h-80 overflow-y-auto">
          <!-- Name -->
          <div>
            <label
              class="block text-sm mb-1.5"
              style="color: var(--text-secondary)"
            >
              实例名称
            </label>
            <input
              v-model="name"
              type="text"
              class="input"
              placeholder="例如: 默认实例"
            />
          </div>

          <!-- Port -->
          <div>
            <label
              class="block text-sm mb-1.5"
              style="color: var(--text-secondary)"
            >
              调试端口
            </label>
            <input
              v-model.number="port"
              type="number"
              class="input"
              min="1024"
              max="65535"
              placeholder="9222"
            />
          </div>

          <!-- User Data Directory (only for new instances) -->
          <div v-if="!isEdit">
            <label
              class="block text-sm mb-1.5"
              style="color: var(--text-secondary)"
            >
              数据目录
              <span class="text-xs" style="color: var(--text-muted)"
                >（可选）</span
              >
            </label>
            <div class="flex gap-2">
              <input
                v-model="userDataDir"
                type="text"
                class="input flex-1"
                placeholder="留空则自动创建"
              />
              <button
                type="button"
                class="btn btn-secondary btn-sm flex-shrink-0"
                :disabled="browsingDirectory"
                @click="browseDirectory"
                title="浏览..."
              >
                <!-- 正常状态：文件夹图标 -->
                <svg
                  v-if="!browsingDirectory"
                  class="w-4 h-4"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                >
                  <path
                    d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"
                  />
                </svg>
                <!-- 加载状态：圆形旋转图标 -->
                <svg
                  v-else
                  class="w-4 h-4 animate-spin"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2"
                >
                  <circle cx="12" cy="12" r="10" stroke-opacity="0.25" />
                  <path d="M12 2a10 10 0 0 1 10 10" />
                </svg>
              </button>
            </div>
            <p class="text-xs mt-1" style="color: var(--text-muted)">
              {{
                baseDir
                  ? `留空则自动创建于: ${normalizePath(baseDir)}`
                  : '指定 Chrome 用户数据目录，留空则自动生成'
              }}
            </p>
            <p v-if="browseError" class="text-xs mt-1" style="color: var(--status-connecting)">
              {{ browseError }}
            </p>
          </div>

          <!-- Show current directory for edit mode -->
          <div v-if="isEdit && instance">
            <label
              class="block text-sm mb-1.5"
              style="color: var(--text-secondary)"
            >
              数据目录
            </label>
            <div
              class="input text-sm truncate"
              style="background: var(--bg-elevated); cursor: default"
              :title="normalizePath(instance.userDataDir)"
            >
              {{ normalizePath(instance.userDataDir) }}
            </div>
            <p class="text-xs mt-1" style="color: var(--text-muted)">
              数据目录创建后不可修改
            </p>
          </div>

          <!-- Auto Start -->
          <div class="flex items-center justify-between">
            <span class="text-sm">应用启动时自动开启</span>
            <button
              class="switch"
              :data-checked="autoStart"
              @click="autoStart = !autoStart"
            >
              <span class="switch-thumb" />
            </button>
          </div>

          <!-- Error -->
          <div
            v-if="error"
            class="p-3 rounded-lg text-sm bg-red-500/10 text-red-400"
          >
            {{ error }}
          </div>
        </div>

        <!-- Actions -->
        <div class="flex gap-3 mt-6">
          <button
            class="btn btn-secondary flex-1"
            :disabled="loading"
            @click="$emit('close')"
          >
            取消
          </button>
          <button
            class="btn btn-primary flex-1"
            :disabled="loading"
            @click="handleSave"
          >
            {{ loading ? '保存中...' : '保存' }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
