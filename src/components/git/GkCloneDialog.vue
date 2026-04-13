<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { shellModals } from "../../stores/shellUi";
import { cloneRepository, errorBanner } from "../../stores/repoWorkspace";

const { t } = useI18n();

const cloneUrl = ref("");
const parentDir = ref("");
const busy = ref(false);

async function pickParent() {
  const r = await open({ directory: true, multiple: false });
  if (r === null) return;
  parentDir.value = Array.isArray(r) ? r[0] : r;
}

function close() {
  shellModals.clone = false;
}

async function useSshUrl() {
  const u = cloneUrl.value.trim();
  if (!u) return;
  try {
    const next = await invoke<string | null>("git_suggest_ssh_url", { url: u });
    if (next) cloneUrl.value = next;
  } catch {
    /* preview */
  }
}

async function runClone() {
  if (!cloneUrl.value.trim() || !parentDir.value) return;
  busy.value = true;
  errorBanner.value = "";
  try {
    await cloneRepository(cloneUrl.value.trim(), parentDir.value);
    cloneUrl.value = "";
    close();
  } catch (e) {
    errorBanner.value = t("git.errorClone") + ": " + String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="shellModals.clone"
      class="fixed inset-0 z-[100] flex items-center justify-center bg-black/50 p-4"
      role="dialog"
      aria-modal="true"
      :aria-label="t('menu.fileClone')"
      @click.self="close"
    >
      <div
        class="w-full max-w-md rounded-xl border border-zinc-200 bg-white p-6 shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
      >
        <h2 class="text-base font-semibold text-zinc-900 dark:text-neutral-100">
          {{ t("menu.fileClone") }}
        </h2>
        <div class="mt-4 space-y-3">
          <label class="block text-[11px] font-medium uppercase tracking-wide text-neutral-500">{{
            t("git.cloneUrl")
          }}</label>
          <div class="flex flex-col gap-2 sm:flex-row sm:items-center">
            <input
              v-model="cloneUrl"
              type="url"
              class="input-app min-w-0 flex-1"
              :placeholder="t('git.cloneUrlPlaceholder')"
            />
            <button type="button" class="btn-secondary shrink-0 text-xs" @click="useSshUrl">
              {{ t("git.cloneUseSsh") }}
            </button>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <button type="button" class="btn-secondary text-xs" @click="pickParent">
              {{ t("git.clonePickParent") }}
            </button>
            <span v-if="parentDir" class="max-w-full truncate text-xs text-neutral-500">{{ parentDir }}</span>
          </div>
        </div>
        <div class="mt-6 flex justify-end gap-2">
          <button type="button" class="btn-secondary" :disabled="busy" @click="close">
            {{ t("common.cancel") }}
          </button>
          <button
            type="button"
            class="btn-primary"
            :disabled="busy || !cloneUrl.trim() || !parentDir"
            @click="runClone"
          >
            {{ t("git.cloneRun") }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
