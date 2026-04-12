<script setup lang="ts">
import { FolderTree, List } from "lucide-vue-next";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  buildChangeTree,
  flattenChangesForSection,
} from "../../utils/changePathsToTree";
import {
  selectFileForDiff,
  selectFileForPreview,
  status,
} from "../../stores/repoWorkspace";
import GkChangeFileList from "./GkChangeFileList.vue";
import GkChangeTreeView from "./GkChangeTreeView.vue";

const { t } = useI18n();

const viewMode = ref<"list" | "tree">("list");

const stagedTree = computed(() =>
  status.value ? buildChangeTree(flattenChangesForSection(status.value, "staged")) : [],
);
const workingTree = computed(() =>
  status.value ? buildChangeTree(flattenChangesForSection(status.value, "working")) : [],
);

async function onTreePick(path: string, group: "staged" | "unstaged" | "untracked") {
  if (group === "staged") {
    await selectFileForDiff(path, true);
  } else if (group === "untracked") {
    await selectFileForPreview(path);
  } else {
    await selectFileForDiff(path, false);
  }
}
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col overflow-hidden px-2 py-3">
    <header class="shrink-0 space-y-2 px-1">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div>
          <h2 class="text-[11px] font-semibold uppercase tracking-wide text-neutral-500">
            {{ t("gk.changesPanelTitle") }}
          </h2>
          <p class="mt-1 text-[10px] leading-snug text-neutral-600 dark:text-neutral-500">
            {{ t("gk.changesPanelHint") }}
          </p>
        </div>
        <div
          class="flex shrink-0 items-center rounded-md border border-zinc-200 p-0.5 dark:border-white/10"
          role="group"
          :aria-label="t('gk.changesViewToggle')"
        >
          <button
            type="button"
            class="flex items-center gap-1 rounded px-2 py-1 text-[10px] font-medium transition-colors"
            :class="
              viewMode === 'list'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/10 dark:text-white'
                : 'text-neutral-500 hover:bg-white/50 dark:hover:bg-white/5'
            "
            @click="viewMode = 'list'"
          >
            <List class="h-3 w-3" aria-hidden="true" />
            {{ t("gk.changesViewList") }}
          </button>
          <button
            type="button"
            class="flex items-center gap-1 rounded px-2 py-1 text-[10px] font-medium transition-colors"
            :class="
              viewMode === 'tree'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/10 dark:text-white'
                : 'text-neutral-500 hover:bg-white/50 dark:hover:bg-white/5'
            "
            @click="viewMode = 'tree'"
          >
            <FolderTree class="h-3 w-3" aria-hidden="true" />
            {{ t("gk.changesViewTree") }}
          </button>
        </div>
      </div>
    </header>

    <p v-if="!status" class="px-2 py-6 text-center text-[11px] text-neutral-500">
      {{ t("git.sectionEmpty") }}
    </p>
    <div v-else class="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden">
      <div class="flex min-h-0 min-h-[100px] flex-1 flex-col overflow-hidden">
        <GkChangeFileList v-if="viewMode === 'list'" variant="staged" density="panel" />
        <div v-else class="flex min-h-0 flex-1 flex-col overflow-hidden">
          <p
            class="mb-1 shrink-0 text-[9px] font-semibold uppercase tracking-wide text-violet-600 dark:text-violet-300"
          >
            {{ t("git.staged") }}
          </p>
          <div class="min-h-0 flex-1 overflow-y-auto rounded-md border border-zinc-200/80 p-2 dark:border-white/5">
            <GkChangeTreeView v-if="stagedTree.length" :nodes="stagedTree" tone="staged" @pick-file="onTreePick" />
            <p v-else class="py-3 text-center text-[10px] text-neutral-500">{{ t("git.sectionEmpty") }}</p>
          </div>
        </div>
      </div>
      <div class="flex min-h-0 min-h-[100px] flex-1 flex-col overflow-hidden">
        <GkChangeFileList v-if="viewMode === 'list'" variant="working" density="panel" />
        <div v-else class="flex min-h-0 flex-1 flex-col overflow-hidden">
          <p
            class="mb-1 shrink-0 text-[9px] font-semibold uppercase tracking-wide text-amber-700 dark:text-amber-300/90"
          >
            {{ t("gk.changesWorkingTree") }}
          </p>
          <div class="min-h-0 flex-1 overflow-y-auto rounded-md border border-zinc-200/80 p-2 dark:border-white/5">
            <GkChangeTreeView v-if="workingTree.length" :nodes="workingTree" tone="working" @pick-file="onTreePick" />
            <p v-else class="py-3 text-center text-[10px] text-neutral-500">{{ t("git.sectionEmpty") }}</p>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
