<script setup lang="ts">
import { AlertTriangle, FolderTree, List, Menu } from "lucide-vue-next";
import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { changesSelStaged, changesSelWorking } from "../../stores/changesSelection";
import { layoutPrefs, setLayoutPref } from "../../stores/layoutPrefs";
import { changesViewMode } from "../../stores/shellUi";
import {
  cherryPickAbort,
  cherryPickContinue,
  conflictState,
  createGitignore,
  gitignoreExists,
  installedEditors,
  loadInstalledEditors,
  mergeAbort,
  openPathInEditor,
  rebaseAbort,
  rebaseContinue,
  refresh,
  stagePaths,
  status,
  unstagePaths,
} from "../../stores/repoWorkspace";
import { buildChangeTree, flattenChangesForSection } from "../../utils/changePathsToTree";
import GkChangeFileList from "./GkChangeFileList.vue";
import GkChangeTreeView from "./GkChangeTreeView.vue";
import GkCommitForm from "./GkCommitForm.vue";
import GkInspector from "./GkInspector.vue";

const { t } = useI18n();

const stagedTree = computed(() =>
  status.value ? buildChangeTree(flattenChangesForSection(status.value, "staged")) : [],
);
const workingTree = computed(() =>
  status.value ? buildChangeTree(flattenChangesForSection(status.value, "working")) : [],
);

const workingFileCount = computed(() => {
  const s = status.value;
  if (!s) return 0;
  return s.unstaged.length + s.untracked.length;
});
const stagedFileCount = computed(() => status.value?.staged.length ?? 0);

const selWorkingCount = computed(() => changesSelWorking.value.size);
const selStagedCount = computed(() => changesSelStaged.value.size);
const toolsOpen = ref(false);
const hasGitignore = ref(true);
const conflictEditorId = ref("");
const conflictBusy = ref(false);

async function refreshGitignoreState() {
  try {
    hasGitignore.value = await gitignoreExists();
  } catch {
    hasGitignore.value = true;
  }
}

onMounted(() => {
  changesViewMode.value = layoutPrefs.localChangesViewMode;
  void loadInstalledEditors();
  void refreshGitignoreState();
});

watch(changesViewMode, (mode) => {
  setLayoutPref("localChangesViewMode", mode);
});

watch(
  () => status.value?.branch,
  () => {
    void refreshGitignoreState();
  },
);

watch(installedEditors, (rows) => {
  if (!rows.length) {
    conflictEditorId.value = "";
    return;
  }
  if (!rows.some((e) => e.id === conflictEditorId.value)) {
    conflictEditorId.value = rows[0].id;
  }
});

const conflictOpLabel = computed(() => {
  const op = conflictState.value.in_progress_operation;
  if (op === "rebase") return t("gk.conflictOpRebase");
  if (op === "cherry-pick") return t("gk.conflictOpCherryPick");
  if (op === "merge") return t("gk.conflictOpMerge");
  return t("gk.conflictOpUnknown");
});

async function openConflictInEditor(path: string) {
  if (!conflictEditorId.value) return;
  await openPathInEditor(path, conflictEditorId.value);
}

async function continueConflictFlow() {
  const op = conflictState.value.in_progress_operation;
  if (!op || conflictBusy.value) return;
  conflictBusy.value = true;
  try {
    if (op === "rebase") await rebaseContinue();
    else if (op === "cherry-pick") await cherryPickContinue();
    await refresh();
  } finally {
    conflictBusy.value = false;
  }
}

async function abortConflictFlow() {
  const op = conflictState.value.in_progress_operation;
  if (!op || conflictBusy.value) return;
  conflictBusy.value = true;
  try {
    if (op === "rebase") await rebaseAbort();
    else if (op === "cherry-pick") await cherryPickAbort();
    else if (op === "merge") await mergeAbort();
    await refresh();
  } finally {
    conflictBusy.value = false;
  }
}

async function onCreateGitignore() {
  await createGitignore();
  hasGitignore.value = true;
  toolsOpen.value = false;
}

async function bulkStageWorking() {
  const paths = [...changesSelWorking.value];
  if (paths.length === 0) return;
  await stagePaths(paths);
}

async function bulkUnstageStaged() {
  const paths = [...changesSelStaged.value];
  if (paths.length === 0) return;
  await unstagePaths(paths);
}

const splitColsActive = ref(false);
const splitRowsActive = ref(false);
const RESIZER_PX = 4;

function onInspectorResizeStart(ev: PointerEvent) {
  ev.preventDefault();
  splitColsActive.value = true;
  const onMove = (moveEv: PointerEvent) => {
    const w = window.innerWidth - moveEv.clientX;
    setLayoutPref("localInspectorWidth", Math.round(Math.min(900, Math.max(320, w))));
  };
  const onUp = () => {
    splitColsActive.value = false;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

function onRowsResizeStart(ev: PointerEvent) {
  ev.preventDefault();
  splitRowsActive.value = true;
  const host = (ev.currentTarget as HTMLElement).closest("[data-local-split-host]") as HTMLElement | null;
  if (!host) return;
  const onMove = (moveEv: PointerEvent) => {
    const r = host.getBoundingClientRect();
    if (r.height <= 0) return;
    const pct = ((moveEv.clientY - r.top) / r.height) * 100;
    setLayoutPref("localTopPanePct", Math.round(Math.min(75, Math.max(25, pct))));
  };
  const onUp = () => {
    splitRowsActive.value = false;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 flex-row bg-white dark:bg-[#14171e]">
    <div class="flex min-h-0 min-w-0 flex-1 flex-col">
      <header
        class="relative flex h-8 shrink-0 items-center justify-end gap-2 border-b border-zinc-200 px-2 dark:border-white/10"
      >
        <div class="relative mr-auto">
          <button
            type="button"
            class="icon-btn h-7 w-7"
            :title="t('gk.localTools')"
            @click="toolsOpen = !toolsOpen"
          >
            <Menu class="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <div
            v-if="toolsOpen"
            class="absolute left-0 top-8 z-20 min-w-[220px] rounded-md border border-zinc-200 bg-white p-1 shadow-lg dark:border-white/10 dark:bg-[#252a33]"
          >
            <button
              v-if="!hasGitignore"
              type="button"
              class="block w-full rounded px-2 py-1.5 text-left text-[11px] text-zinc-800 hover:bg-zinc-100 dark:text-neutral-200 dark:hover:bg-white/10"
              @click="onCreateGitignore"
            >
              {{ t("gk.addGitignoreFile") }}
            </button>
            <p v-else class="px-2 py-1.5 text-[11px] text-neutral-500">
              {{ t("gk.gitignoreAlreadyExists") }}
            </p>
          </div>
        </div>
        <div
          class="flex shrink-0 items-center gap-0.5 rounded-lg border border-zinc-300/90 p-0.5 dark:border-white/15"
          role="tablist"
          :aria-label="t('gk.changesViewToggle')"
        >
          <button
            type="button"
            role="tab"
            class="flex items-center gap-1 rounded-md px-2 py-1 text-[10px] font-semibold transition-colors"
            :class="
              changesViewMode === 'list'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
            "
            :aria-selected="changesViewMode === 'list'"
            @click="changesViewMode = 'list'"
          >
            <List class="h-3 w-3 shrink-0" aria-hidden="true" />
            {{ t("gk.changesViewList") }}
          </button>
          <button
            type="button"
            role="tab"
            class="flex items-center gap-1 rounded-md px-2 py-1 text-[10px] font-semibold transition-colors"
            :class="
              changesViewMode === 'tree'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
            "
            :aria-selected="changesViewMode === 'tree'"
            @click="changesViewMode = 'tree'"
          >
            <FolderTree class="h-3 w-3 shrink-0" aria-hidden="true" />
            {{ t("gk.changesViewTree") }}
          </button>
        </div>
      </header>

      <div
        v-if="conflictState.has_conflicts"
        class="mx-2 mt-2 rounded-md border border-amber-300 bg-amber-50 p-2 text-[11px] dark:border-amber-500/40 dark:bg-amber-500/10"
      >
        <div class="flex items-center gap-2 text-amber-800 dark:text-amber-200">
          <AlertTriangle class="h-3.5 w-3.5" />
          <span class="font-semibold">{{ t("gk.conflictsDetected", { op: conflictOpLabel }) }}</span>
        </div>
        <div class="mt-2 flex flex-wrap items-center gap-2">
          <select
            v-if="installedEditors.length > 0"
            v-model="conflictEditorId"
            class="rounded border border-amber-300 bg-white px-2 py-1 text-[11px] text-zinc-800 dark:border-amber-500/40 dark:bg-[#10151d] dark:text-neutral-200"
          >
            <option v-for="ed in installedEditors" :key="ed.id" :value="ed.id">{{ ed.label }}</option>
          </select>
          <button
            type="button"
            class="rounded border border-amber-400 bg-white px-2 py-1 text-[11px] font-semibold text-amber-800 hover:bg-amber-100 dark:border-amber-500/40 dark:bg-[#10151d] dark:text-amber-200 dark:hover:bg-amber-500/20"
            :disabled="!conflictState.conflicted_paths.length || !conflictEditorId"
            @click="openConflictInEditor(conflictState.conflicted_paths[0])"
          >
            {{ t("gk.openFirstConflictInEditor") }}
          </button>
          <button
            type="button"
            class="rounded border border-amber-400 bg-white px-2 py-1 text-[11px] font-semibold text-amber-800 hover:bg-amber-100 disabled:opacity-60 dark:border-amber-500/40 dark:bg-[#10151d] dark:text-amber-200 dark:hover:bg-amber-500/20"
            :disabled="conflictBusy || !conflictState.in_progress_operation"
            @click="continueConflictFlow"
          >
            {{ t("gk.continueAfterResolve") }}
          </button>
          <button
            type="button"
            class="rounded border border-red-300 bg-white px-2 py-1 text-[11px] font-semibold text-red-700 hover:bg-red-50 disabled:opacity-60 dark:border-red-500/40 dark:bg-[#10151d] dark:text-red-300 dark:hover:bg-red-500/20"
            :disabled="conflictBusy || !conflictState.in_progress_operation"
            @click="abortConflictFlow"
          >
            {{ t("gk.abortOperation") }}
          </button>
        </div>
        <ul class="mt-2 max-h-24 overflow-auto font-mono text-[10px] text-amber-900 dark:text-amber-200/90">
          <li v-for="p in conflictState.conflicted_paths" :key="p" class="truncate">
            {{ p }}
          </li>
        </ul>
      </div>

      <div class="flex min-h-0 flex-1 flex-col" data-local-split-host>
        <template v-if="changesViewMode === 'list'">
          <div
            class="flex min-h-0 min-w-0 flex-col"
            :style="{ height: `calc(${layoutPrefs.localTopPanePct}% - ${RESIZER_PX / 2}px)` }"
          >
            <GkChangeFileList variant="working" density="panel" />
          </div>
          <div
            class="h-1 shrink-0 cursor-row-resize bg-zinc-200/90 transition-colors hover:bg-violet-500/30 dark:bg-white/10"
            :class="splitRowsActive ? 'bg-violet-500/40' : ''"
            @pointerdown="onRowsResizeStart"
          />
          <div
            class="flex min-h-0 min-w-0 flex-col"
            :style="{ height: `calc(${100 - layoutPrefs.localTopPanePct}% - ${RESIZER_PX / 2}px)` }"
          >
            <GkChangeFileList variant="staged" density="panel" />
          </div>
        </template>
        <template v-else>
          <div
            class="flex min-h-0 min-w-0 flex-col overflow-hidden"
            :style="{ height: `calc(${layoutPrefs.localTopPanePct}% - ${RESIZER_PX / 2}px)` }"
          >
            <div
              class="flex h-9 shrink-0 flex-nowrap items-center justify-between gap-1 border-b border-zinc-200 px-2 py-1 dark:border-white/10"
            >
              <div class="flex min-w-0 items-center gap-2">
                <span
                  class="text-[10px] font-semibold uppercase tracking-wide text-amber-700 dark:text-amber-300/90"
                >
                  {{ t("gk.changesWorkingTree") }}
                </span>
                <span class="text-[10px] text-neutral-500">{{ workingFileCount }}</span>
              </div>
              <div class="flex h-6 min-w-0 shrink-0 items-center justify-end">
                <button
                  v-if="selWorkingCount > 0"
                  type="button"
                  class="rounded px-2 py-0.5 text-[10px] font-medium uppercase text-emerald-600 hover:bg-emerald-500/15 dark:text-emerald-400"
                  @click="bulkStageWorking"
                >
                  {{ t("gk.stageSelected", { count: selWorkingCount }) }}
                </button>
              </div>
            </div>
            <div class="min-h-0 flex-1 overflow-y-auto px-2 py-1">
              <GkChangeTreeView v-if="workingTree.length" :nodes="workingTree" variant="working" />
              <p v-else class="py-2 text-center text-[10px] text-neutral-500">{{ t("git.sectionEmpty") }}</p>
            </div>
          </div>
          <div
            class="h-1 shrink-0 cursor-row-resize bg-zinc-200/90 transition-colors hover:bg-violet-500/30 dark:bg-white/10"
            :class="splitRowsActive ? 'bg-violet-500/40' : ''"
            @pointerdown="onRowsResizeStart"
          />
          <div
            class="flex min-h-0 min-w-0 flex-col overflow-hidden"
            :style="{ height: `calc(${100 - layoutPrefs.localTopPanePct}% - ${RESIZER_PX / 2}px)` }"
          >
            <div
              class="flex h-9 shrink-0 flex-nowrap items-center justify-between gap-1 border-b border-zinc-200 px-2 py-1 dark:border-white/10"
            >
              <div class="flex min-w-0 items-center gap-2">
                <span
                  class="text-[10px] font-semibold uppercase tracking-wide text-violet-600 dark:text-violet-300"
                >
                  {{ t("git.staged") }}
                </span>
                <span class="text-[10px] text-neutral-500">{{ stagedFileCount }}</span>
              </div>
              <div class="flex h-6 min-w-0 shrink-0 items-center justify-end">
                <button
                  v-if="selStagedCount > 0"
                  type="button"
                  class="rounded px-2 py-0.5 text-[10px] font-medium uppercase text-neutral-500 hover:bg-white/10 dark:text-neutral-400"
                  @click="bulkUnstageStaged"
                >
                  {{ t("gk.unstageSelected", { count: selStagedCount }) }}
                </button>
              </div>
            </div>
            <div class="min-h-0 flex-1 overflow-y-auto px-2 py-1">
              <GkChangeTreeView v-if="stagedTree.length" :nodes="stagedTree" variant="staged" />
              <p v-else class="py-2 text-center text-[10px] text-neutral-500">{{ t("git.sectionEmpty") }}</p>
            </div>
          </div>
        </template>
      </div>
    </div>

    <div
      class="w-1 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-violet-500/30"
      :class="splitColsActive ? 'bg-violet-500/40' : ''"
      @pointerdown="onInspectorResizeStart"
    />

    <div
      class="flex min-h-0 shrink-0 flex-col border-l border-zinc-200 bg-zinc-50 dark:border-white/10 dark:bg-[#1a1f2a]"
      :style="{ width: `${layoutPrefs.localInspectorWidth}px`, maxWidth: '100%' }"
    >
      <GkInspector class="min-h-0 flex-1 !w-full max-w-none" />
      <GkCommitForm />
    </div>
  </div>
</template>
