<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import ThemeToggle from "./ThemeToggle.vue";

const { t } = useI18n();
const version = ref<string>("");

onMounted(async () => {
  try {
    version.value = await invoke<string>("get_app_version");
  } catch {
    version.value = "—";
  }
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
    <div class="flex min-h-0 flex-1">
      <aside
        class="w-56 shrink-0 bg-neutral-200/60 px-3 py-4 text-sm dark:bg-neutral-900/60"
      >
        <p class="font-medium text-neutral-600 dark:text-neutral-300">
          {{ t("shell.sidebar") }}
        </p>
        <p class="mt-6 text-neutral-500 dark:text-neutral-500">
          {{ t("health.statusOk") }}
        </p>
      </aside>
      <main class="min-w-0 flex-1 bg-neutral-50 px-4 py-4 dark:bg-neutral-950">
        <p class="text-sm text-neutral-600 dark:text-neutral-400">
          {{ t("shell.main") }}
        </p>
      </main>
      <aside
        class="hidden w-48 shrink-0 bg-neutral-200/40 px-3 py-4 text-sm lg:block dark:bg-neutral-900/40"
      >
        <p class="font-medium text-neutral-600 dark:text-neutral-300">
          {{ t("shell.inspector") }}
        </p>
      </aside>
    </div>
  </div>
</template>
