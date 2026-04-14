<script setup lang="ts">
import { open } from "@tauri-apps/plugin-dialog";
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  cloneRepository,
  errorBanner,
  loadRecentList,
  openRepository,
  recentRepos,
} from "../../stores/repoWorkspace";

const { t } = useI18n();

const cloneUrl = ref("");
const parentDir = ref("");
const busy = ref(false);

onMounted(() => {
  void loadRecentList();
});

function projectNameFromPath(path: string): string {
  const parts = path.split(/[/\\]/).filter(Boolean);
  return parts[parts.length - 1] || path;
}

async function pickParent() {
  const r = await open({ directory: true, multiple: false });
  if (r === null) return;
  parentDir.value = Array.isArray(r) ? r[0] : r;
}

async function runClone() {
  if (!cloneUrl.value.trim() || !parentDir.value) return;
  busy.value = true;
  errorBanner.value = "";
  try {
    await cloneRepository(cloneUrl.value.trim(), parentDir.value);
    cloneUrl.value = "";
  } catch (e) {
    errorBanner.value = t("git.errorClone") + ": " + String(e);
  } finally {
    busy.value = false;
  }
}

async function runOpen() {
  const r = await open({ directory: true, multiple: false });
  if (r === null) return;
  const path = Array.isArray(r) ? r[0] : r;
  busy.value = true;
  errorBanner.value = "";
  try {
    await openRepository(path);
  } catch (e) {
    errorBanner.value = t("git.errorOpen") + ": " + String(e);
  } finally {
    busy.value = false;
  }
}

async function openRecent(path: string) {
  busy.value = true;
  errorBanner.value = "";
  try {
    await openRepository(path);
  } catch (e) {
    errorBanner.value = t("git.errorOpen") + ": " + String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div
    class="flex min-h-0 flex-1 flex-col items-center justify-center overflow-auto bg-zinc-100/80 px-6 py-12 dark:bg-[#0d1117]"
  >
    <div
      class="w-full max-w-lg rounded-xl border border-zinc-200 bg-white p-8 shadow-sm dark:border-white/10 dark:bg-[#1e2229]"
    >
      <h1 class="text-lg font-semibold text-zinc-900 dark:text-neutral-100">
        {{ t("git.welcomeTitle") }}
      </h1>
      <p class="mt-2 text-sm text-zinc-500 dark:text-neutral-500">
        {{ t("git.selectHint") }}
      </p>

      <div class="mt-8 space-y-3">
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
        <button
          type="button"
          class="btn-primary w-full"
          :disabled="busy || !cloneUrl.trim() || !parentDir"
          @click="runClone"
        >
          {{ t("git.cloneRun") }}
        </button>
        <button type="button" class="btn-secondary w-full" :disabled="busy" @click="runOpen">
          {{ t("git.openRepo") }}
        </button>
      </div>

      <div class="mt-8 border-t border-zinc-200 pt-6 dark:border-white/10">
        <p class="mb-2 text-[11px] font-medium uppercase tracking-wide text-neutral-500">
          {{ t("gk.openRecent") }}
        </p>
        <p v-if="!recentRepos.length" class="text-sm text-neutral-600">{{ t("git.noRecent") }}</p>
        <ul v-else class="max-h-40 space-y-1 overflow-y-auto text-sm">
          <li v-for="p in recentRepos" :key="p">
            <button
              type="button"
              class="block w-full truncate rounded-md px-3 py-2 text-left text-neutral-600 transition-colors hover:bg-zinc-100 hover:text-zinc-900 dark:text-neutral-400 dark:hover:bg-white/5 dark:hover:text-neutral-200"
              :title="p"
              :disabled="busy"
              @click="openRecent(p)"
            >
              {{ projectNameFromPath(p) }}
            </button>
          </li>
        </ul>
      </div>
    </div>
  </div>
</template>
