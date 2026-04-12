<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { errorBanner, isRepoOpen, restoreSession } from "../stores/repoWorkspace";
import GitCenterPanel from "./git/GitCenterPanel.vue";
import GitChangesColumn from "./git/GitChangesColumn.vue";
import GitSidebar from "./git/GitSidebar.vue";
import ThemeToggle from "./ThemeToggle.vue";

const { t } = useI18n();
const version = ref<string>("");

onMounted(async () => {
  try {
    version.value = await invoke<string>("get_app_version");
  } catch {
    version.value = "—";
  }
  await restoreSession();
});
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col bg-neutral-100 text-neutral-900 dark:bg-neutral-950 dark:text-neutral-100"
  >
    <header
      class="flex shrink-0 items-center justify-between border-b border-neutral-200/80 px-4 py-2 dark:border-neutral-800/80"
    >
      <h1 class="text-lg font-semibold tracking-tight">{{ t("app.title") }}</h1>
      <div class="flex items-center gap-3">
        <span class="text-xs text-neutral-500 dark:text-neutral-400">
          {{ t("health.versionLabel") }}: {{ version }}
        </span>
        <ThemeToggle />
      </div>
    </header>
    <p
      v-if="errorBanner"
      class="shrink-0 border-b border-red-500/30 bg-red-500/10 px-4 py-2 text-sm text-red-800 dark:text-red-200"
    >
      {{ errorBanner }}
    </p>
    <div class="flex min-h-0 flex-1">
      <GitSidebar />
      <template v-if="isRepoOpen">
        <GitCenterPanel class="h-full min-h-0" />
        <GitChangesColumn />
      </template>
      <div
        v-else
        class="flex flex-1 items-center justify-center p-8 text-center text-neutral-500"
      >
        {{ t("git.selectHint") }}
      </div>
    </div>
  </div>
</template>
