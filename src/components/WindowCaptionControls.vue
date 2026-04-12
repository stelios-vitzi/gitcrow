<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const maximized = ref(false);

const win = getCurrentWindow();

/**
 * No `onResized` subscription: the first event can still run while the OS is starting a drag, and
 * `isMaximized()` IPC competes with native move. Sync on load, after our maximize button, and when
 * restoring from minimized (wrong icon after Aero snap alone is a rare tradeoff).
 */
async function syncMaximized() {
  try {
    maximized.value = await win.isMaximized();
  } catch {
    maximized.value = false;
  }
}

onMounted(() => {
  void syncMaximized();
});

function onMinimize() {
  void win.minimize();
}

async function onToggleMaximize() {
  await win.toggleMaximize();
  await syncMaximized();
}

function onClose() {
  void win.close();
}
</script>

<template>
  <div class="flex h-full shrink-0 items-stretch text-zinc-600 dark:text-neutral-400">
    <button
      type="button"
      class="flex h-full w-[46px] shrink-0 items-center justify-center border-0 bg-transparent transition-colors hover:bg-zinc-200/90 dark:hover:bg-white/10"
      :title="t('window.minimize')"
      :aria-label="t('window.minimize')"
      @click="onMinimize"
    >
      <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <path fill="currentColor" d="M0 6.75h12v-1.5H0z" />
      </svg>
    </button>
    <button
      type="button"
      class="flex h-full w-[46px] shrink-0 items-center justify-center border-0 bg-transparent transition-colors hover:bg-zinc-200/90 dark:hover:bg-white/10"
      :title="maximized ? t('window.restore') : t('window.maximize')"
      :aria-label="maximized ? t('window.restore') : t('window.maximize')"
      @click="onToggleMaximize"
    >
      <!-- maximize -->
      <svg
        v-if="!maximized"
        xmlns="http://www.w3.org/2000/svg"
        width="12"
        height="12"
        viewBox="0 0 12 12"
        aria-hidden="true"
      >
        <path
          fill="none"
          stroke="currentColor"
          stroke-width="1.25"
          d="M2.5 2.5h7v7h-7z"
        />
      </svg>
      <!-- restore -->
      <svg
        v-else
        xmlns="http://www.w3.org/2000/svg"
        width="12"
        height="12"
        viewBox="0 0 12 12"
        aria-hidden="true"
      >
        <path
          fill="none"
          stroke="currentColor"
          stroke-width="1.25"
          d="M4 1.5h6.5v6.5H4zM1.5 4h6.5v6.5H1.5z"
        />
      </svg>
    </button>
    <button
      type="button"
      class="flex h-full w-[46px] shrink-0 items-center justify-center border-0 bg-transparent transition-colors hover:bg-red-600 hover:text-white dark:hover:bg-red-600 dark:hover:text-white"
      :title="t('window.close')"
      :aria-label="t('window.close')"
      @click="onClose"
    >
      <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
        <path
          fill="currentColor"
          d="M6.94 6L11.47 1.47 10.53.53 6 5.06 1.47.53.53 1.47 5.06 6 .53 10.53l.94.94L6 6.94l4.53 4.53.94-.94L6.94 6z"
        />
      </svg>
    </button>
  </div>
</template>
