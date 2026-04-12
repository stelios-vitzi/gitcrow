<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { FileEntry } from "../../types/git";
import {
  selectFileForDiff,
  selectFileForPreview,
  stagePaths,
  status,
  submitCommit,
  unstagePaths,
} from "../../stores/repoWorkspace";

const { t } = useI18n();

const subject = ref("");
const body = ref("");
const committing = ref(false);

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

async function onCommit() {
  if (!subject.value.trim()) return;
  committing.value = true;
  try {
    await submitCommit(subject.value.trim(), body.value);
    subject.value = "";
    body.value = "";
  } finally {
    committing.value = false;
  }
}
</script>

<template>
  <div
    class="flex max-h-[min(40vh,360px)] min-h-[200px] shrink-0 flex-col border-t border-zinc-200 bg-zinc-100 dark:border-white/10 dark:bg-[#181c24]"
  >
    <header
      class="flex h-8 shrink-0 items-center border-b border-zinc-200 px-3 text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:border-white/10 dark:text-neutral-500"
    >
      {{ t("gk.stagingWorkbench") }}
    </header>

    <div class="flex min-h-0 flex-1 flex-col lg:flex-row">
      <div class="flex min-h-0 min-w-0 flex-1 divide-x divide-zinc-200 dark:divide-white/10">
        <!-- Staged -->
        <div class="flex min-h-0 min-w-0 flex-1 flex-col">
          <div
            class="flex shrink-0 items-center justify-between border-b border-zinc-200 px-2 py-1.5 dark:border-white/10"
          >
            <span class="text-[10px] font-semibold uppercase tracking-wide text-violet-600 dark:text-violet-300">{{
              t("git.staged")
            }}</span>
            <span class="text-[10px] text-neutral-500">{{ stagedCount }}</span>
          </div>
          <ul class="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-2">
            <li
              v-for="e in status?.staged ?? []"
              :key="rowKey('s', e)"
              class="group flex items-center gap-1 rounded-md px-1.5 py-1 text-[12px] hover:bg-white/5"
            >
              <button
                type="button"
                class="min-w-0 flex-1 truncate text-left text-neutral-800 dark:text-neutral-200"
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
            <li v-if="status && !status.staged.length" class="py-3 text-center text-[11px] text-neutral-500">
              {{ t("git.sectionEmpty") }}
            </li>
          </ul>
        </div>

        <!-- Unstaged -->
        <div class="flex min-h-0 min-w-0 flex-1 flex-col">
          <div
            class="flex shrink-0 items-center justify-between border-b border-zinc-200 px-2 py-1.5 dark:border-white/10"
          >
            <span class="text-[10px] font-semibold uppercase tracking-wide text-amber-700 dark:text-amber-300/90">{{
              t("git.unstaged")
            }}</span>
            <span class="text-[10px] text-neutral-500">{{ unstagedCount }}</span>
          </div>
          <ul class="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-2">
            <li
              v-for="e in status?.unstaged ?? []"
              :key="rowKey('u', e)"
              class="group flex items-center gap-1 rounded-md px-1.5 py-1 text-[12px] hover:bg-white/5"
            >
              <button
                type="button"
                class="min-w-0 flex-1 truncate text-left text-neutral-800 dark:text-neutral-200"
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
            <li v-if="status && !status.unstaged.length" class="py-3 text-center text-[11px] text-neutral-500">
              {{ t("git.sectionEmpty") }}
            </li>
          </ul>
        </div>

        <!-- Untracked -->
        <div class="flex min-h-0 w-full min-w-[140px] max-w-[200px] flex-1 flex-col lg:max-w-[220px]">
          <div
            class="flex shrink-0 items-center justify-between border-b border-zinc-200 px-2 py-1.5 dark:border-white/10"
          >
            <span class="text-[10px] font-semibold uppercase tracking-wide text-neutral-500">{{
              t("git.untracked")
            }}</span>
            <span class="text-[10px] text-neutral-500">{{ untrackedCount }}</span>
          </div>
          <ul class="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-2">
            <li
              v-for="e in status?.untracked ?? []"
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
            <li v-if="status && !status.untracked.length" class="py-3 text-center text-[11px] text-neutral-500">
              {{ t("git.sectionEmpty") }}
            </li>
          </ul>
        </div>
      </div>

      <!-- Commit column -->
      <div
        class="flex w-full shrink-0 flex-col gap-2 border-t border-zinc-200 bg-white p-3 dark:border-white/10 dark:bg-[#14171e] lg:w-[340px] lg:border-l lg:border-t-0"
      >
        <label class="block text-[10px] font-semibold uppercase tracking-wide text-neutral-500">{{
          t("git.commitSubject")
        }}</label>
        <input
          v-model="subject"
          type="text"
          class="input-app w-full"
          :placeholder="t('git.commitSubjectPlaceholder')"
        />
        <label class="block text-[10px] font-semibold uppercase tracking-wide text-neutral-500">{{
          t("git.commitBody")
        }}</label>
        <textarea
          v-model="body"
          rows="2"
          class="input-app min-h-[52px] w-full resize-none"
          :placeholder="t('git.commitBodyPlaceholder')"
        />
        <button
          type="button"
          class="mt-auto w-full rounded-md bg-emerald-600 px-3 py-2.5 text-sm font-semibold text-white shadow-sm transition-colors hover:bg-emerald-500 disabled:cursor-not-allowed disabled:opacity-40 dark:bg-emerald-500 dark:hover:bg-emerald-400"
          :disabled="committing || !subject.trim()"
          @click="onCommit"
        >
          {{ t("git.commitRun") }}
        </button>
      </div>
    </div>
  </div>
</template>
