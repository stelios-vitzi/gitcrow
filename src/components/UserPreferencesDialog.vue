<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { userPrefsOpen } from "../stores/shellUi";
import ThemeToggle from "./ThemeToggle.vue";

const { t } = useI18n();
const version = ref<string>("");

async function loadVersion() {
  try {
    version.value = await invoke<string>("get_app_version");
  } catch {
    version.value = "—";
  }
}

watch(
  userPrefsOpen,
  (open) => {
    if (open) void loadVersion();
  },
  { immediate: true },
);

function close() {
  userPrefsOpen.value = false;
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="userPrefsOpen"
      class="fixed inset-0 z-[100] flex items-center justify-center bg-black/50 p-4"
      role="dialog"
      aria-modal="true"
      :aria-label="t('prefs.title')"
      @click.self="close"
    >
      <div
        class="w-full max-w-md rounded-xl border border-zinc-200 bg-white p-6 shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
      >
        <h2 class="text-base font-semibold text-zinc-900 dark:text-neutral-100">
          {{ t("prefs.title") }}
        </h2>

        <div class="mt-6 space-y-4">
          <div>
            <p class="text-[11px] font-medium uppercase tracking-wide text-neutral-500">
              {{ t("prefs.appearance") }}
            </p>
            <div class="mt-2 flex items-center justify-between gap-3">
              <span class="text-sm text-zinc-700 dark:text-neutral-300">{{ t("theme.toggle") }}</span>
              <ThemeToggle />
            </div>
          </div>

          <div class="border-t border-zinc-200 pt-4 dark:border-white/10">
            <p class="text-[11px] font-medium uppercase tracking-wide text-neutral-500">
              {{ t("health.versionLabel") }}
            </p>
            <p class="mt-2 font-mono text-sm text-zinc-800 dark:text-neutral-200">{{ version }}</p>
          </div>
        </div>

        <div class="mt-6 flex justify-end">
          <button type="button" class="btn-secondary" @click="close">
            {{ t("common.cancel") }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
