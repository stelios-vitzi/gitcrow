<script setup lang="ts">
import { open } from "@tauri-apps/plugin-dialog";
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  cloneRepository,
  closeRepository,
  errorBanner,
  isRepoOpen,
  loadRecentList,
  openRepository,
  recentRepos,
  refresh,
  selectFileForPreview,
  summary,
  tree,
} from "../../stores/repoWorkspace";
import FileTree from "./FileTree.vue";

const { t } = useI18n();

const cloneUrl = ref("");
const parentDir = ref("");
const busy = ref(false);

onMounted(() => {
  void loadRecentList();
});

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

function onTreePick(path: string) {
  void selectFileForPreview(path);
}
</script>

<template>
  <aside
    class="flex h-full min-h-0 w-72 shrink-0 flex-col border-r border-neutral-200/80 bg-neutral-200/40 dark:border-neutral-800/80 dark:bg-neutral-900/40"
  >
    <div class="shrink-0 space-y-3 border-b border-neutral-200/80 p-3 dark:border-neutral-800/80">
      <template v-if="!isRepoOpen">
        <p class="text-sm font-medium text-neutral-700 dark:text-neutral-200">
          {{ t("git.welcomeTitle") }}
        </p>
        <label class="block text-xs text-neutral-500">{{ t("git.cloneUrl") }}</label>
        <input
          v-model="cloneUrl"
          type="url"
          class="w-full rounded-md border border-neutral-300 bg-white px-2 py-1.5 text-sm dark:border-neutral-700 dark:bg-neutral-950"
          :placeholder="t('git.cloneUrlPlaceholder')"
        />
        <div class="flex flex-wrap gap-2">
          <button
            type="button"
            class="rounded-md bg-neutral-300 px-2 py-1 text-xs dark:bg-neutral-800"
            @click="pickParent"
          >
            {{ t("git.clonePickParent") }}
          </button>
          <span v-if="parentDir" class="max-w-full truncate text-xs text-neutral-500">{{
            parentDir
          }}</span>
        </div>
        <button
          type="button"
          class="w-full rounded-md bg-emerald-600 px-3 py-2 text-sm font-medium text-white disabled:opacity-50"
          :disabled="busy || !cloneUrl.trim() || !parentDir"
          @click="runClone"
        >
          {{ t("git.cloneRun") }}
        </button>
        <button
          type="button"
          class="w-full rounded-md border border-neutral-400 px-3 py-2 text-sm dark:border-neutral-600"
          :disabled="busy"
          @click="runOpen"
        >
          {{ t("git.openRepo") }}
        </button>
      </template>
      <template v-else>
        <div class="flex items-start justify-between gap-2">
          <div class="min-w-0">
            <p class="truncate text-sm font-semibold">{{ summary?.path }}</p>
            <p class="text-xs text-neutral-500">
              {{ t("shell.branch") }}: {{ summary?.branch }}
            </p>
          </div>
        </div>
        <div class="flex gap-2">
          <button
            type="button"
            class="rounded-md bg-neutral-300 px-2 py-1 text-xs dark:bg-neutral-800"
            :disabled="busy"
            @click="refresh"
          >
            {{ t("shell.refresh") }}
          </button>
          <button
            type="button"
            class="rounded-md px-2 py-1 text-xs text-red-600 dark:text-red-400"
            @click="closeRepository"
          >
            {{ t("shell.closeRepo") }}
          </button>
        </div>
      </template>

      <div>
        <p class="mb-1 text-xs font-medium text-neutral-500">{{ t("git.recent") }}</p>
        <p v-if="!recentRepos.length" class="text-xs text-neutral-400">{{ t("git.noRecent") }}</p>
        <ul v-else class="max-h-28 space-y-1 overflow-y-auto text-xs">
          <li v-for="p in recentRepos" :key="p">
            <button
              type="button"
              class="block w-full truncate rounded px-1 py-0.5 text-left hover:bg-neutral-300/80 dark:hover:bg-neutral-800"
              :disabled="busy"
              @click="openRecent(p)"
            >
              {{ p }}
            </button>
          </li>
        </ul>
      </div>
    </div>

    <div v-if="isRepoOpen" class="min-h-0 flex-1 overflow-y-auto p-2">
      <p class="mb-2 text-xs font-medium text-neutral-500">{{ t("git.treeTitle") }}</p>
      <FileTree :nodes="tree" @pick="onTreePick" />
    </div>
  </aside>
</template>
