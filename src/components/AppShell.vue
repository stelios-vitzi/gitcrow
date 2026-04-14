<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import { openPreferencesModal } from "../stores/appModal";
import { showLeftPanel } from "../stores/shellUi";
import { errorBanner, isRepoOpen, refresh, restoreSession } from "../stores/repoWorkspace";
import { setupRemoteProgressListener } from "../stores/remoteSync";
import GkAppModal from "./GkAppModal.vue";
import GkCloneDialog from "./git/GkCloneDialog.vue";
import GkGitCommandsDialog from "./git/GkGitCommandsDialog.vue";
import GkRemoteSyncDialog from "./git/GkRemoteSyncDialog.vue";
import GkRepoWorkspace from "./git/GkRepoWorkspace.vue";
import GkLanding from "./git/GkLanding.vue";
import GkLeftPanel from "./git/GkLeftPanel.vue";
import GkMenuBar from "./git/GkMenuBar.vue";
import GkRepoTabBar from "./git/GkRepoTabBar.vue";
import GkToolbar from "./git/GkToolbar.vue";
import WindowCaptionControls from "./WindowCaptionControls.vue";

const { t } = useI18n();

/** Clicking the drag strip focuses the WebView and fires `window` `focus`, which used to run a full git `refresh()` and blocked native drag from starting. */
let suppressActivationRefreshUntil = 0;
let activationRefreshTimer: ReturnType<typeof setTimeout> | undefined;

function onTitleDragPointerDown() {
  suppressActivationRefreshUntil = performance.now() + 900;
}

function scheduleActivationRefresh() {
  if (!isRepoOpen.value) return;
  if (activationRefreshTimer !== undefined) {
    clearTimeout(activationRefreshTimer);
  }
  activationRefreshTimer = setTimeout(() => {
    activationRefreshTimer = undefined;
    if (performance.now() < suppressActivationRefreshUntil) return;
    void refresh();
  }, 120);
}

function onWindowFocus() {
  scheduleActivationRefresh();
}

function onDocumentVisibilityChange() {
  if (document.visibilityState !== "visible") return;
  scheduleActivationRefresh();
}

function onPrefsShortcut(ev: KeyboardEvent) {
  if ((ev.ctrlKey || ev.metaKey) && ev.key === ",") {
    ev.preventDefault();
    openPreferencesModal();
  }
}

onMounted(async () => {
  await setupRemoteProgressListener();
  await restoreSession();
  window.addEventListener("focus", onWindowFocus);
  document.addEventListener("visibilitychange", onDocumentVisibilityChange);
  window.addEventListener("keydown", onPrefsShortcut);
});

onBeforeUnmount(() => {
  if (activationRefreshTimer !== undefined) {
    clearTimeout(activationRefreshTimer);
  }
  window.removeEventListener("focus", onWindowFocus);
  document.removeEventListener("visibilitychange", onDocumentVisibilityChange);
  window.removeEventListener("keydown", onPrefsShortcut);
});
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col bg-zinc-50 text-zinc-900 dark:bg-[#0d1117] dark:text-neutral-100"
  >
    <header
      class="grid h-10 shrink-0 select-none grid-cols-[auto_minmax(0,1fr)_auto] items-stretch gap-0 border-b border-zinc-200 bg-white dark:border-white/10 dark:bg-[#131313]"
    >
      <div class="app-no-drag relative z-20 flex min-w-0 items-center gap-2 px-2 pl-3 sm:pl-4">
        <span
          class="shrink-0 text-[13px] font-semibold tracking-tight text-zinc-900 dark:text-neutral-100"
          >{{ t("app.title") }}</span
        >
        <GkMenuBar />
      </div>
      <div
        data-tauri-drag-region
        class="titlebar-drag-zone min-h-10 min-w-0"
        @pointerdown.capture="onTitleDragPointerDown"
      />
      <div class="titlebar-interactive app-no-drag flex h-full min-w-0 shrink-0 items-stretch justify-end gap-0">
        <WindowCaptionControls />
      </div>
    </header>

    <GkAppModal />

    <GkRepoTabBar v-if="isRepoOpen" />

    <p
      v-if="errorBanner"
      class="shrink-0 border-b border-red-500/20 bg-red-950/40 px-4 py-2 text-sm text-red-200"
    >
      {{ errorBanner }}
    </p>

    <GkLanding v-if="!isRepoOpen" />

    <div v-else class="flex min-h-0 flex-1 flex-col">
      <GkToolbar />
      <div class="flex min-h-0 flex-1">
        <GkLeftPanel v-if="showLeftPanel" />
        <GkRepoWorkspace class="min-h-0 min-w-0 flex-1" />
      </div>
    </div>

    <GkCloneDialog />
    <GkGitCommandsDialog />
    <GkRemoteSyncDialog />
  </div>
</template>

