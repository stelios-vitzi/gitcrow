<script setup lang="ts">
import { FolderTree, List } from "lucide-vue-next";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { GkMenuItem } from "../../types/contextMenu";
import {
  bottomWorkspaceTab,
  changesViewMode,
  filesViewMode,
} from "../../stores/shellUi";
import {
  buildChangeTree,
  flattenChangesForSection,
} from "../../utils/changePathsToTree";
import { flattenTreeFilePaths } from "../../utils/flattenHeadTree";
import {
  errorBanner,
  selectFileForDiff,
  selectFileForPreview,
  status,
  submitCommit,
  tree,
} from "../../stores/repoWorkspace";
import FileTree from "./FileTree.vue";
import GkChangeFileList from "./GkChangeFileList.vue";
import GkChangeTreeView from "./GkChangeTreeView.vue";
import GkContextMenu from "./GkContextMenu.vue";

const { t } = useI18n();

const subject = ref("");
const body = ref("");
const committing = ref(false);

const stagedTree = computed(() =>
  status.value ? buildChangeTree(flattenChangesForSection(status.value, "staged")) : [],
);
const workingTree = computed(() =>
  status.value ? buildChangeTree(flattenChangesForSection(status.value, "working")) : [],
);

const headFileRows = computed(() => flattenTreeFilePaths(tree.value));

async function onTreePick(path: string, group: "staged" | "unstaged" | "untracked") {
  if (group === "staged") {
    await selectFileForDiff(path, true);
  } else if (group === "untracked") {
    await selectFileForPreview(path);
  } else {
    await selectFileForDiff(path, false);
  }
}

async function onHeadPick(path: string) {
  await selectFileForPreview(path);
}

const headCtxOpen = ref(false);
const headCtxX = ref(0);
const headCtxY = ref(0);
const headCtxPath = ref<string | null>(null);

function onHeadFileContext(path: string, ev: MouseEvent) {
  headCtxPath.value = path;
  headCtxX.value = ev.clientX;
  headCtxY.value = ev.clientY;
  headCtxOpen.value = true;
}

const headCtxItems = computed((): GkMenuItem[] => [{ id: "copy", label: t("ctx.file.copyPath") }]);

async function onHeadCtxSelect(id: string) {
  if (id !== "copy" || !headCtxPath.value) return;
  try {
    await navigator.clipboard.writeText(headCtxPath.value);
  } catch (e) {
    errorBanner.value = String(e);
  }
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
    class="flex max-h-[min(45vh,420px)] min-h-[200px] shrink-0 flex-col border-t border-zinc-200 bg-zinc-100 dark:border-white/10 dark:bg-[#181c24]"
  >
    <!-- Primary: Files | Changes -->
    <div
      class="flex h-9 shrink-0 items-center gap-1 border-b border-zinc-200 px-2 dark:border-white/10 sm:px-3"
      role="tablist"
      :aria-label="t('gk.bottomWorkspaceTabs')"
    >
      <button
        type="button"
        role="tab"
        class="rounded-md px-2.5 py-1 text-[11px] font-semibold transition-colors"
        :class="
          bottomWorkspaceTab === 'files'
            ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
            : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
        "
        :aria-selected="bottomWorkspaceTab === 'files'"
        @click="bottomWorkspaceTab = 'files'"
      >
        {{ t("gk.bottomTabFiles") }}
      </button>
      <button
        type="button"
        role="tab"
        class="rounded-md px-2.5 py-1 text-[11px] font-semibold transition-colors"
        :class="
          bottomWorkspaceTab === 'changes'
            ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
            : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
        "
        :aria-selected="bottomWorkspaceTab === 'changes'"
        @click="bottomWorkspaceTab = 'changes'"
      >
        {{ t("gk.bottomTabChanges") }}
      </button>
    </div>

    <!-- HEAD files -->
    <template v-if="bottomWorkspaceTab === 'files'">
      <header
        class="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-zinc-200 px-2 dark:border-white/10 sm:px-3"
      >
        <span
          class="min-w-0 truncate text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-500"
        >
          {{ t("git.explorerTitle") }}
        </span>
        <div
          class="flex shrink-0 items-center gap-0.5 rounded-lg border border-zinc-300/90 p-0.5 dark:border-white/15"
          role="tablist"
          :aria-label="t('gk.filesViewToggle')"
        >
          <button
            type="button"
            role="tab"
            class="flex items-center gap-1 rounded-md px-2 py-1 text-[10px] font-semibold transition-colors"
            :class="
              filesViewMode === 'list'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
            "
            :aria-selected="filesViewMode === 'list'"
            @click="filesViewMode = 'list'"
          >
            <List class="h-3 w-3 shrink-0" aria-hidden="true" />
            {{ t("gk.changesViewList") }}
          </button>
          <button
            type="button"
            role="tab"
            class="flex items-center gap-1 rounded-md px-2 py-1 text-[10px] font-semibold transition-colors"
            :class="
              filesViewMode === 'tree'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
            "
            :aria-selected="filesViewMode === 'tree'"
            @click="filesViewMode = 'tree'"
          >
            <FolderTree class="h-3 w-3 shrink-0" aria-hidden="true" />
            {{ t("gk.changesViewTree") }}
          </button>
        </div>
      </header>
      <div class="min-h-0 flex-1 overflow-y-auto p-2 sm:p-3">
        <FileTree v-if="filesViewMode === 'tree'" :nodes="tree" @pick="onHeadPick" @file-context="onHeadFileContext" />
        <ul v-else class="space-y-0.5">
          <li v-for="row in headFileRows" :key="row.path">
            <button
              type="button"
              class="flex w-full truncate rounded px-1.5 py-1 text-left font-mono text-[11px] text-zinc-800 hover:bg-zinc-200/90 dark:text-neutral-200 dark:hover:bg-neutral-800"
              @click="onHeadPick(row.path)"
              @contextmenu.prevent.stop="onHeadFileContext(row.path, $event)"
            >
              {{ row.path }}
            </button>
          </li>
          <li v-if="!headFileRows.length" class="py-4 text-center text-[10px] text-neutral-500">
            {{ t("git.sectionEmpty") }}
          </li>
        </ul>
      </div>
    </template>

    <!-- Staging / changes -->
    <template v-else>
      <header
        class="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-zinc-200 px-2 dark:border-white/10 sm:px-3"
      >
        <span
          class="min-w-0 truncate text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:text-neutral-500"
        >
          {{ t("gk.stagingWorkbench") }}
        </span>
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

      <div class="flex min-h-0 flex-1 flex-col lg:flex-row">
        <div class="flex min-h-0 min-w-0 flex-1 divide-x divide-zinc-200 dark:divide-white/10">
          <!-- List mode -->
          <template v-if="changesViewMode === 'list'">
            <GkChangeFileList variant="staged" density="bar" />
            <GkChangeFileList variant="working" density="bar" />
          </template>
          <!-- Tree mode -->
          <template v-else>
            <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
              <p
                class="shrink-0 border-b border-zinc-200 px-2 py-1 text-[9px] font-semibold uppercase tracking-wide text-violet-600 dark:border-white/10 dark:text-violet-300"
              >
                {{ t("git.staged") }}
              </p>
              <div class="min-h-0 flex-1 overflow-y-auto p-2">
                <GkChangeTreeView
                  v-if="stagedTree.length"
                  :nodes="stagedTree"
                  tone="staged"
                  @pick-file="onTreePick"
                />
                <p v-else class="py-2 text-center text-[10px] text-neutral-500">{{ t("git.sectionEmpty") }}</p>
              </div>
            </div>
            <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
              <p
                class="shrink-0 border-b border-zinc-200 px-2 py-1 text-[9px] font-semibold uppercase tracking-wide text-amber-700 dark:border-white/10 dark:text-amber-300/90"
              >
                {{ t("gk.changesWorkingTree") }}
              </p>
              <div class="min-h-0 flex-1 overflow-y-auto p-2">
                <GkChangeTreeView
                  v-if="workingTree.length"
                  :nodes="workingTree"
                  tone="working"
                  @pick-file="onTreePick"
                />
                <p v-else class="py-2 text-center text-[10px] text-neutral-500">{{ t("git.sectionEmpty") }}</p>
              </div>
            </div>
          </template>
        </div>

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
    </template>

    <GkContextMenu
      :open="headCtxOpen"
      :x="headCtxX"
      :y="headCtxY"
      :items="headCtxItems"
      @close="headCtxOpen = false"
      @select="onHeadCtxSelect"
    />
  </div>
</template>
