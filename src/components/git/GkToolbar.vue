<script setup lang="ts">
import {
  ArrowDownToLine,
  ArrowUpFromLine,
  CircleHelp,
  CloudDownload,
  History,
  Undo2,
  Redo2,
  RotateCw,
  Terminal,
} from "lucide-vue-next";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  errorBanner,
  openGitBashForCurrentRepo,
  openRepository,
  redoAvailable,
  redoLastGitAction,
  recentRepos,
  refresh,
  summary,
  undoAvailable,
  undoLastGitAction,
  unpushedCommitOids,
} from "../../stores/repoWorkspace";
import { remoteGitRunning, runRemoteGitOp } from "../../stores/remoteSync";
import { shellModals } from "../../stores/shellUi";

const { t } = useI18n();

const busy = ref(false);
const recentOpen = ref(false);

const toolbarBusy = computed(() => busy.value || remoteGitRunning.value);

const unpushedCount = computed(() => unpushedCommitOids.value.length);

const repoLabel = computed(() => {
  const p = summary.value?.path;
  if (!p) return "";
  const parts = p.split(/[/\\]/).filter(Boolean);
  return parts[parts.length - 1] || p;
});

function projectNameFromPath(path: string): string {
  const parts = path.split(/[/\\]/).filter(Boolean);
  return parts[parts.length - 1] || path;
}

async function runRemote(kind: "fetch" | "pull" | "push") {
  errorBanner.value = "";
  await runRemoteGitOp(kind);
}

async function onRefresh() {
  busy.value = true;
  try {
    await refresh();
  } finally {
    busy.value = false;
  }
}

async function onUndo() {
  errorBanner.value = "";
  try {
    await undoLastGitAction();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function onRedo() {
  errorBanner.value = "";
  try {
    await redoLastGitAction();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function onOpenGitBash() {
  errorBanner.value = "";
  try {
    await openGitBashForCurrentRepo();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function pickRecent(path: string) {
  recentOpen.value = false;
  errorBanner.value = "";
  try {
    await openRepository(path);
  } catch (e) {
    errorBanner.value = t("git.errorOpen") + ": " + String(e);
  }
}

function onRecentToggle(e: Event) {
  recentOpen.value = (e.target as HTMLDetailsElement).open;
}

function openGitCommands() {
  shellModals.gitCommands = true;
}
</script>

<template>
  <div
    class="app-no-drag grid h-11 w-full shrink-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-2 border-b border-zinc-200 bg-zinc-100 px-2 sm:px-3 dark:border-white/10 dark:bg-[#1e2229]"
    role="toolbar"
    :aria-label="t('gk.toolbarAria')"
  >
    <!-- Left: repo context -->
    <div class="min-w-0 justify-self-start">
      <p class="truncate text-sm font-semibold text-zinc-900 dark:text-neutral-100" :title="summary?.path">
        {{ repoLabel }}
      </p>
      <p class="truncate text-[11px] text-neutral-500">
        {{ t("shell.branch") }}
        <span
          class="ml-1 rounded-md bg-emerald-500/15 px-2 py-0.5 font-mono text-[11px] text-emerald-700 dark:text-emerald-300"
          >{{ summary?.branch }}</span
        >
      </p>
    </div>

    <!-- Center: remote actions -->
    <div class="flex items-center justify-center gap-0.5 sm:gap-1">
      <button
        type="button"
        class="gk-toolbar-btn"
        :title="t('gk.undoLastAction')"
        :disabled="toolbarBusy || !undoAvailable"
        @click="onUndo"
      >
        <Undo2 aria-hidden="true" />
        <span class="hidden sm:inline">{{ t("gk.undoShort") }}</span>
      </button>
      <button
        type="button"
        class="gk-toolbar-btn"
        :title="t('gk.redoLastAction')"
        :disabled="toolbarBusy || !redoAvailable"
        @click="onRedo"
      >
        <Redo2 aria-hidden="true" />
        <span class="hidden sm:inline">{{ t("gk.redoShort") }}</span>
      </button>
      <button
        type="button"
        class="gk-toolbar-btn"
        :title="t('gk.fetch')"
        :disabled="toolbarBusy"
        @click="runRemote('fetch')"
      >
        <CloudDownload aria-hidden="true" />
        <span class="hidden sm:inline">{{ t("gk.fetch") }}</span>
      </button>
      <button
        type="button"
        class="gk-toolbar-btn"
        :title="t('gk.pull')"
        :disabled="toolbarBusy"
        @click="runRemote('pull')"
      >
        <ArrowDownToLine aria-hidden="true" />
        <span class="hidden sm:inline">{{ t("gk.pull") }}</span>
      </button>
      <span class="relative inline-flex">
        <button
          type="button"
          class="gk-toolbar-btn"
          :title="unpushedCount ? t('gk.pushUnpushedHint', { count: unpushedCount }) : t('gk.push')"
          :disabled="toolbarBusy"
          @click="runRemote('push')"
        >
          <ArrowUpFromLine aria-hidden="true" />
          <span class="hidden sm:inline">{{ t("gk.push") }}</span>
        </button>
        <span
          v-if="unpushedCount > 0"
          class="pointer-events-none absolute -right-1 -top-1 flex h-4 min-w-[1rem] items-center justify-center rounded-full bg-orange-500 px-1 text-[10px] font-bold leading-none text-white shadow"
          aria-hidden="true"
        >
          {{ unpushedCount > 9 ? "9+" : unpushedCount }}
        </span>
      </span>
    </div>

    <!-- Right: recent + refresh + close -->
    <div class="flex min-w-0 items-center justify-end gap-0.5">
      <details class="relative" :open="recentOpen" @toggle="onRecentToggle">
        <summary
          class="gk-toolbar-btn list-none cursor-pointer select-none [&::-webkit-details-marker]:hidden"
          :title="t('gk.openRecent')"
        >
          <History aria-hidden="true" />
        </summary>
        <ul
          class="absolute right-0 z-20 mt-1 max-h-56 min-w-[240px] overflow-y-auto rounded-md border border-zinc-200 bg-white py-1 text-sm shadow-lg dark:border-white/10 dark:bg-[#252a33]"
        >
          <li v-if="!recentRepos.length" class="px-3 py-2 text-neutral-500">{{ t("git.noRecent") }}</li>
          <li v-for="p in recentRepos" :key="p">
            <button
              type="button"
              class="block w-full truncate px-3 py-2 text-left text-neutral-700 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/5"
              :title="p"
              @click="pickRecent(p)"
            >
              {{ projectNameFromPath(p) }}
            </button>
          </li>
        </ul>
      </details>
      <button
        type="button"
        class="icon-btn"
        :title="t('gk.openGitBash')"
        :disabled="toolbarBusy"
        @click="onOpenGitBash"
      >
        <Terminal aria-hidden="true" />
      </button>
      <button
        type="button"
        class="icon-btn"
        :title="t('gk.gitCommandsTitle')"
        @click="openGitCommands"
      >
        <CircleHelp aria-hidden="true" />
      </button>

      <button
        type="button"
        class="icon-btn"
        :title="t('shell.refresh')"
        :disabled="toolbarBusy"
        @click="onRefresh"
      >
        <RotateCw
          aria-hidden="true"
          class="motion-safe:transition-transform"
          :class="{ 'motion-safe:animate-spin': busy }"
        />
      </button>
    </div>
  </div>
</template>
