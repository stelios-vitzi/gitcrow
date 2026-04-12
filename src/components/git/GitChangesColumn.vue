<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import type { FileEntry } from "../../types/git";
import {
  history,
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

function rowClass(e: FileEntry) {
  return e.path;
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

function formatTime(sec: number) {
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(sec * 1000));
}
</script>

<template>
  <aside
    class="flex h-full min-h-0 w-96 shrink-0 flex-col border-l border-neutral-200/80 bg-neutral-100/50 dark:border-neutral-800/80 dark:bg-neutral-950/50"
  >
    <div class="min-h-0 flex-[2] space-y-3 overflow-y-auto p-2">
      <section v-if="status">
        <h3 class="mb-1 text-xs font-semibold uppercase tracking-wide text-neutral-500">
          {{ t("git.staged") }}
        </h3>
        <ul class="space-y-1 text-xs">
          <li
            v-for="e in status.staged"
            :key="'s-' + rowClass(e)"
            class="flex items-center gap-1 rounded bg-neutral-200/50 px-1 py-0.5 dark:bg-neutral-900/60"
          >
            <button
              type="button"
              class="min-w-0 flex-1 truncate text-left hover:underline"
              @click="pickStaged(e.path)"
            >
              <span class="text-neutral-400">{{ e.label }}</span>
              {{ e.path }}
            </button>
            <button
              type="button"
              class="shrink-0 rounded px-1 py-0.5 text-[10px] uppercase text-neutral-500 hover:bg-neutral-300/80 dark:hover:bg-neutral-800"
              @click="unstagePaths([e.path])"
            >
              {{ t("git.unstage") }}
            </button>
          </li>
          <li v-if="!status.staged.length" class="text-neutral-400">—</li>
        </ul>

        <h3 class="mb-1 mt-3 text-xs font-semibold uppercase tracking-wide text-neutral-500">
          {{ t("git.unstaged") }}
        </h3>
        <ul class="space-y-1 text-xs">
          <li
            v-for="e in status.unstaged"
            :key="'u-' + rowClass(e)"
            class="flex items-center gap-1 rounded px-1 py-0.5 hover:bg-neutral-200/40 dark:hover:bg-neutral-900/40"
          >
            <button
              type="button"
              class="min-w-0 flex-1 truncate text-left hover:underline"
              @click="pickUnstaged(e.path)"
            >
              <span class="text-neutral-400">{{ e.label }}</span>
              {{ e.path }}
            </button>
            <button
              type="button"
              class="shrink-0 rounded px-1 py-0.5 text-[10px] uppercase text-emerald-700 hover:bg-emerald-500/20 dark:text-emerald-400"
              @click="stagePaths([e.path])"
            >
              {{ t("git.stage") }}
            </button>
          </li>
          <li v-if="!status.unstaged.length" class="text-neutral-400">—</li>
        </ul>

        <h3 class="mb-1 mt-3 text-xs font-semibold uppercase tracking-wide text-neutral-500">
          {{ t("git.untracked") }}
        </h3>
        <ul class="space-y-1 text-xs">
          <li
            v-for="e in status.untracked"
            :key="'n-' + rowClass(e)"
            class="flex items-center gap-1 rounded px-1 py-0.5"
          >
            <button
              type="button"
              class="min-w-0 flex-1 truncate text-left hover:underline"
              @click="pickUntracked(e.path)"
            >
              <span class="text-neutral-400">{{ e.label }}</span>
              {{ e.path }}
            </button>
            <button
              type="button"
              class="shrink-0 rounded px-1 py-0.5 text-[10px] uppercase text-emerald-700 hover:bg-emerald-500/20 dark:text-emerald-400"
              @click="stagePaths([e.path])"
            >
              {{ t("git.stage") }}
            </button>
          </li>
          <li v-if="!status.untracked.length" class="text-neutral-400">—</li>
        </ul>
      </section>
    </div>

    <section class="shrink-0 space-y-2 border-t border-neutral-200/80 p-2 dark:border-neutral-800/80">
      <label class="block text-xs text-neutral-500">{{ t("git.commitSubject") }}</label>
      <input
        v-model="subject"
        type="text"
        class="w-full rounded-md border border-neutral-300 bg-white px-2 py-1.5 text-sm dark:border-neutral-700 dark:bg-neutral-950"
        :placeholder="t('git.commitSubjectPlaceholder')"
      />
      <label class="block text-xs text-neutral-500">{{ t("git.commitBody") }}</label>
      <textarea
        v-model="body"
        rows="3"
        class="w-full resize-none rounded-md border border-neutral-300 bg-white px-2 py-1.5 text-sm dark:border-neutral-700 dark:bg-neutral-950"
        :placeholder="t('git.commitBodyPlaceholder')"
      />
      <button
        type="button"
        class="w-full rounded-md bg-emerald-600 px-3 py-2 text-sm font-medium text-white disabled:opacity-50"
        :disabled="committing || !subject.trim()"
        @click="onCommit"
      >
        {{ t("git.commitRun") }}
      </button>
    </section>

    <section class="min-h-0 flex-[2] overflow-y-auto border-t border-neutral-200/80 p-2 dark:border-neutral-800/80">
      <h3 class="mb-2 text-xs font-semibold uppercase tracking-wide text-neutral-500">
        {{ t("git.historyTitle") }}
      </h3>
      <p v-if="!history.length" class="text-xs text-neutral-400">{{ t("git.historyEmpty") }}</p>
      <ul v-else class="space-y-2 text-xs">
        <li
          v-for="c in history"
          :key="c.id"
          class="rounded border border-transparent px-1 py-1 hover:border-neutral-300/80 dark:hover:border-neutral-700/80"
        >
          <p class="font-medium text-neutral-800 dark:text-neutral-100">{{ c.summary }}</p>
          <p class="text-neutral-500">{{ c.author }} · {{ formatTime(c.time_unix) }}</p>
          <p class="truncate font-mono text-[10px] text-neutral-400">{{ c.id.slice(0, 7) }}</p>
        </li>
      </ul>
    </section>
  </aside>
</template>
