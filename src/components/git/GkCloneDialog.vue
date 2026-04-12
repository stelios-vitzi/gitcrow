<script setup lang="ts">
import { open } from "@tauri-apps/plugin-dialog";
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { cloneDialogOpen } from "../../stores/shellUi";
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
  cloneDialogOpen.value = false;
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
      v-if="cloneDialogOpen"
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
          <input
            v-model="cloneUrl"
            type="url"
            class="input-app w-full"
            :placeholder="t('git.cloneUrlPlaceholder')"
          />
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
