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
  branches,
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
import { remoteGitRunning, runRemoteGitOp, type PullRunOptions, type PushRunOptions } from "../../stores/remoteSync";
import { shellModals } from "../../stores/shellUi";

const { t } = useI18n();

const busy = ref(false);
const recentOpen = ref(false);
const remoteOptionsOpen = ref<null | "pull" | "push">(null);
const pullRebase = ref(false);
const pullAutoStash = ref(false);
const pushForce = ref(false);
const pushTags = ref(false);
const selectedRemote = ref("origin");
const selectedBranch = ref("");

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
  if (kind === "fetch") {
    await runRemoteGitOp(kind);
    return;
  }
  const b = summary.value?.branch?.trim();
  selectedBranch.value = b || "main";
  const remotes = branches.value
    .filter((x) => x.is_remote)
    .map((x) => x.name.split("/")[0] || "origin");
  selectedRemote.value = remotes[0] || "origin";
  remoteOptionsOpen.value = kind;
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

function closeRemoteOptions() {
  remoteOptionsOpen.value = null;
}

async function confirmRemoteOptions() {
  if (!remoteOptionsOpen.value) return;
  const kind = remoteOptionsOpen.value;
  errorBanner.value = "";
  try {
    if (kind === "pull") {
      const opts: PullRunOptions = {
        remote: selectedRemote.value,
        branch: selectedBranch.value,
        rebase: pullRebase.value,
        autostash: pullAutoStash.value,
      };
      await runRemoteGitOp("pull", opts);
    } else {
      const opts: PushRunOptions = {
        remote: selectedRemote.value,
        branch: selectedBranch.value,
        force: pushForce.value,
        tags: pushTags.value,
      };
      await runRemoteGitOp("push", opts);
    }
    remoteOptionsOpen.value = null;
  } catch (e) {
    errorBanner.value = String(e);
  }
}

const remoteNames = computed(() => {
  const s = new Set<string>();
  for (const b of branches.value) {
    if (!b.is_remote) continue;
    const r = b.name.split("/")[0];
    if (r) s.add(r);
  }
  if (s.size === 0) s.add("origin");
  return [...s];
});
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
  <Teleport to="body">
    <div
      v-if="remoteOptionsOpen"
      class="fixed inset-0 z-[160] flex items-center justify-center bg-black/55 p-4"
      @click.self="closeRemoteOptions"
    >
      <div
        class="w-full max-w-[520px] rounded-xl border border-zinc-200 bg-white p-4 shadow-2xl dark:border-white/10 dark:bg-[#1e2229]"
      >
        <div class="mb-3 flex items-center justify-between">
          <h3 class="text-sm font-semibold text-zinc-900 dark:text-neutral-100">
            {{ remoteOptionsOpen === "push" ? t("gk.pushOptionsTitle") : t("gk.pullOptionsTitle") }}
          </h3>
          <button
            type="button"
            class="rounded px-2 py-1 text-xs text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
            @click="closeRemoteOptions"
          >
            {{ t("windowPrefs.close") }}
          </button>
        </div>
        <div class="space-y-2">
          <label class="block text-xs text-zinc-700 dark:text-neutral-300">
            {{ t("gk.remoteFieldRemote") }}
            <select
              v-model="selectedRemote"
              class="mt-1 w-full rounded border border-zinc-300 bg-white px-2 py-1.5 text-xs dark:border-white/15 dark:bg-black/20"
            >
              <option v-for="r in remoteNames" :key="r" :value="r">{{ r }}</option>
            </select>
          </label>
          <label class="block text-xs text-zinc-700 dark:text-neutral-300">
            {{ t("gk.remoteFieldBranch") }}
            <input
              v-model="selectedBranch"
              class="mt-1 w-full rounded border border-zinc-300 bg-white px-2 py-1.5 text-xs dark:border-white/15 dark:bg-black/20"
            />
          </label>
          <label v-if="remoteOptionsOpen === 'pull'" class="mt-1 flex items-center gap-2 text-xs text-zinc-700 dark:text-neutral-300">
            <input v-model="pullRebase" type="checkbox" />
            {{ t("gk.pullOptionRebase") }}
          </label>
          <label v-if="remoteOptionsOpen === 'pull'" class="flex items-center gap-2 text-xs text-zinc-700 dark:text-neutral-300">
            <input v-model="pullAutoStash" type="checkbox" />
            {{ t("gk.pullOptionAutostash") }}
          </label>
          <label v-if="remoteOptionsOpen === 'push'" class="mt-1 flex items-center gap-2 text-xs text-zinc-700 dark:text-neutral-300">
            <input v-model="pushTags" type="checkbox" />
            {{ t("gk.pushOptionTags") }}
          </label>
          <label v-if="remoteOptionsOpen === 'push'" class="flex items-center gap-2 text-xs text-zinc-700 dark:text-neutral-300">
            <input v-model="pushForce" type="checkbox" />
            {{ t("gk.pushOptionForce") }}
          </label>
        </div>
        <div class="mt-4 flex justify-end gap-2">
          <button
            type="button"
            class="rounded px-2 py-1 text-xs text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
            @click="closeRemoteOptions"
          >
            {{ t("common.cancel") }}
          </button>
          <button
            type="button"
            class="rounded bg-violet-600 px-2 py-1 text-xs font-semibold text-white hover:bg-violet-500"
            @click="confirmRemoteOptions"
          >
            {{ remoteOptionsOpen === "push" ? t("gk.push") : t("gk.pull") }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
