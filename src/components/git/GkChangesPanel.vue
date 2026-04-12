<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { FileEntry } from "../../types/git";
import {
  selectFileForDiff,
  selectFileForPreview,
  stagePaths,
  status,
  unstagePaths,
} from "../../stores/repoWorkspace";

const { t } = useI18n();

const stagedCount = computed(() => status.value?.staged.length ?? 0);
const unstagedCount = computed(() => status.value?.unstaged.length ?? 0);
const untrackedCount = computed(() => status.value?.untracked.length ?? 0);

function rowKey(prefix: string, e: FileEntry) {
  return prefix + e.path;
}

async function pickStaged(path: string) {
  await selectFileForDiff(path, true);
}

async function pickUnstaged(path: string) {
  await selectFileForDiff(path, false);
}

async function pickUntracked(path: string) {
  await selectFileForPreview(path);
}
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col space-y-5 overflow-y-auto px-2 py-3">
    <header class="px-1">
      <h2 class="text-[11px] font-semibold uppercase tracking-wide text-neutral-500">
        {{ t("gk.changesPanelTitle") }}
      </h2>
      <p class="mt-1 text-[11px] leading-snug text-neutral-600 dark:text-neutral-500">
        {{ t("gk.changesPanelHint") }}
      </p>
    </header>

    <p v-if="!status" class="px-2 py-6 text-center text-[12px] text-neutral-500">
      {{ t("git.sectionEmpty") }}
    </p>
    <section v-else>
      <div class="mb-1.5 flex items-center justify-between px-1">
        <span class="text-[10px] font-semibold uppercase tracking-wide text-violet-600 dark:text-violet-300">{{
          t("git.staged")
        }}</span>
        <span class="text-[10px] text-neutral-500">{{ stagedCount }}</span>
      </div>
      <ul class="space-y-0.5">
        <li
          v-for="e in status.staged"
          :key="rowKey('s', e)"
          class="group flex items-center gap-1 rounded-md px-1.5 py-1 text-[12px] hover:bg-white/5"
        >
          <button
            type="button"
            class="min-w-0 flex-1 truncate text-left text-zinc-800 dark:text-neutral-200"
            @click="pickStaged(e.path)"
          >
            <span class="mr-1 font-mono text-[10px] text-violet-500">{{ e.label }}</span>
            {{ e.path }}
          </button>
          <button
            type="button"
            class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium uppercase text-neutral-500 opacity-0 transition-opacity hover:bg-white/10 group-hover:opacity-100 dark:text-neutral-400"
            @click="unstagePaths([e.path])"
          >
            {{ t("git.unstage") }}
          </button>
        </li>
        <li v-if="!status.staged.length" class="px-1 py-2 text-[11px] text-neutral-500">
          {{ t("git.sectionEmpty") }}
        </li>
      </ul>

      <div class="mb-1.5 mt-5 flex items-center justify-between px-1">
        <span class="text-[10px] font-semibold uppercase tracking-wide text-amber-700 dark:text-amber-300/90">{{
          t("git.unstaged")
        }}</span>
        <span class="text-[10px] text-neutral-500">{{ unstagedCount }}</span>
      </div>
      <ul class="space-y-0.5">
        <li
          v-for="e in status.unstaged"
          :key="rowKey('u', e)"
          class="group flex items-center gap-1 rounded-md px-1.5 py-1 text-[12px] hover:bg-white/5"
        >
          <button
            type="button"
            class="min-w-0 flex-1 truncate text-left text-zinc-800 dark:text-neutral-200"
            @click="pickUnstaged(e.path)"
          >
            <span class="mr-1 font-mono text-[10px] text-amber-500">{{ e.label }}</span>
            {{ e.path }}
          </button>
          <button
            type="button"
            class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium uppercase text-emerald-600 opacity-0 transition-opacity hover:bg-emerald-500/15 group-hover:opacity-100 dark:text-emerald-400"
            @click="stagePaths([e.path])"
          >
            {{ t("git.stage") }}
          </button>
        </li>
        <li v-if="!status.unstaged.length" class="px-1 py-2 text-[11px] text-neutral-500">
          {{ t("git.sectionEmpty") }}
        </li>
      </ul>

      <div class="mb-1.5 mt-5 flex items-center justify-between px-1">
        <span class="text-[10px] font-semibold uppercase tracking-wide text-neutral-500">{{
          t("git.untracked")
        }}</span>
        <span class="text-[10px] text-neutral-500">{{ untrackedCount }}</span>
      </div>
      <ul class="space-y-0.5">
        <li
          v-for="e in status.untracked"
          :key="rowKey('n', e)"
          class="group flex items-center gap-1 rounded-md px-1.5 py-1 text-[12px] hover:bg-white/5"
        >
          <button
            type="button"
            class="min-w-0 flex-1 truncate text-left text-neutral-600 dark:text-neutral-400"
            @click="pickUntracked(e.path)"
          >
            <span class="mr-1 font-mono text-[10px]">{{ e.label }}</span>
            {{ e.path }}
          </button>
          <button
            type="button"
            class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium uppercase text-emerald-600 opacity-0 transition-opacity hover:bg-emerald-500/15 group-hover:opacity-100 dark:text-emerald-400"
            @click="stagePaths([e.path])"
          >
            {{ t("git.stage") }}
          </button>
        </li>
        <li v-if="!status.untracked.length" class="px-1 py-2 text-[11px] text-neutral-500">
          {{ t("git.sectionEmpty") }}
        </li>
      </ul>
    </section>
  </div>
</template>
