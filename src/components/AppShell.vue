<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { showBottomStaging, showLeftPanel } from "../stores/shellUi";
import { errorBanner, isRepoOpen, refresh, restoreSession } from "../stores/repoWorkspace";
import GkCloneDialog from "./git/GkCloneDialog.vue";
import GkGraphCanvas from "./git/GkGraphCanvas.vue";
import GkInspector from "./git/GkInspector.vue";
import GkLanding from "./git/GkLanding.vue";
import GkLeftPanel from "./git/GkLeftPanel.vue";
import GkMenuBar from "./git/GkMenuBar.vue";
import GkRepoTabBar from "./git/GkRepoTabBar.vue";
import GkStagingBar from "./git/GkStagingBar.vue";
import GkToolbar from "./git/GkToolbar.vue";
import ThemeToggle from "./ThemeToggle.vue";

const { t } = useI18n();
const version = ref<string>("");

function onWindowFocus() {
  if (!isRepoOpen.value) return;
  void refresh();
}

onMounted(async () => {
  try {
    version.value = await invoke<string>("get_app_version");
  } catch {
    version.value = "—";
  }
  await restoreSession();
  window.addEventListener("focus", onWindowFocus);
});

onBeforeUnmount(() => {
  window.removeEventListener("focus", onWindowFocus);
});
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col bg-zinc-50 text-zinc-900 dark:bg-[#0d1117] dark:text-neutral-100"
  >
    <header
      class="app-drag flex h-10 shrink-0 select-none items-center justify-between border-b border-zinc-200 bg-white px-4 dark:border-white/10 dark:bg-[#131313]"
    >
      <div class="flex items-center gap-3">
        <span class="text-[13px] font-semibold tracking-tight text-zinc-900 dark:text-neutral-100">{{
          t("app.title")
        }}</span>
        <span
          v-if="isRepoOpen"
          class="hidden font-mono text-[10px] text-zinc-500 dark:text-neutral-600 sm:inline"
          >v{{ version }}</span
        >
      </div>
      <div class="flex items-center gap-2">
        <span class="hidden text-[10px] text-zinc-500 dark:text-neutral-600 md:inline">{{
          t("health.versionLabel")
        }}</span>
        <span class="hidden font-mono text-[10px] text-zinc-500 dark:text-neutral-500 md:inline">{{
          version
        }}</span>
        <ThemeToggle />
      </div>
    </header>

    <GkMenuBar />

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
        <GkGraphCanvas />
        <GkInspector />
      </div>
      <GkStagingBar v-if="showBottomStaging" />
    </div>

    <GkCloneDialog />
  </div>
</template>

<style scoped>
.app-drag {
  -webkit-app-region: drag;
}
</style>
