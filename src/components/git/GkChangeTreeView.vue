<script setup lang="ts">
import { File, Folder } from "lucide-vue-next";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { GkMenuItem } from "../../types/contextMenu";
import type { ChangeTreeNode } from "../../utils/changePathsToTree";
import { flattenChangeTree } from "../../utils/changePathsToTree";
import {
  deleteUntrackedPath,
  discardWorkdirPaths,
  errorBanner,
  stagePaths,
  unstagePaths,
} from "../../stores/repoWorkspace";
import GkContextMenu from "./GkContextMenu.vue";

const props = withDefaults(
  defineProps<{
    nodes: ChangeTreeNode[];
    /** staged = violet accent, working = amber */
    tone: "staged" | "working";
  }>(),
  {},
);

const emit = defineEmits<{
  pickFile: [path: string, group: "staged" | "unstaged" | "untracked"];
}>();

const { t } = useI18n();

const rows = computed(() => flattenChangeTree(props.nodes));

function onPickFile(path: string, group: "staged" | "unstaged" | "untracked") {
  emit("pickFile", path, group);
}

const ctxOpen = ref(false);
const ctxX = ref(0);
const ctxY = ref(0);
const ctxPath = ref<string | null>(null);
const ctxGroup = ref<"staged" | "unstaged" | "untracked" | null>(null);

function onRowContext(
  ev: MouseEvent,
  path: string,
  group: "staged" | "unstaged" | "untracked",
) {
  ctxPath.value = path;
  ctxGroup.value = group;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

const ctxItems = computed((): GkMenuItem[] => {
  const path = ctxPath.value;
  const group = ctxGroup.value;
  if (!path || !group) return [];
  if (group === "staged") {
    return [
      { id: "unstage", label: t("git.unstage") },
      { id: "copy", label: t("ctx.file.copyPath") },
    ];
  }
  if (group === "untracked") {
    return [
      { id: "stage", label: t("git.stage") },
      { id: "delete", label: t("ctx.file.deleteUntracked"), danger: true },
      { id: "copy", label: t("ctx.file.copyPath") },
    ];
  }
  return [
    { id: "stage", label: t("git.stage") },
    { id: "discard", label: t("ctx.file.discardChanges"), danger: true },
    { id: "copy", label: t("ctx.file.copyPath") },
  ];
});

async function onCtxSelect(id: string) {
  const path = ctxPath.value;
  const group = ctxGroup.value;
  if (!path || !group) return;
  errorBanner.value = "";
  try {
    if (id === "unstage") {
      await unstagePaths([path]);
    } else if (id === "stage") {
      await stagePaths([path]);
    } else if (id === "discard") {
      if (!window.confirm(t("ctx.file.confirmDiscard", { path }))) return;
      await discardWorkdirPaths([path]);
    } else if (id === "delete") {
      if (!window.confirm(t("ctx.file.confirmDeleteUntracked", { path }))) return;
      await deleteUntrackedPath(path);
    } else if (id === "copy") {
      await navigator.clipboard.writeText(path);
    }
  } catch (e) {
    errorBanner.value = String(e);
  }
}
</script>

<template>
  <ul class="space-y-0.5">
    <li
      v-for="(row, i) in rows"
      :key="row.type === 'dir' ? 'd-' + row.depth + '-' + row.name + i : 'f-' + row.file.path"
    >
      <div
        v-if="row.type === 'dir'"
        class="inline-flex items-center gap-1 text-[10px] font-medium text-neutral-600 dark:text-neutral-400"
        :style="{ paddingLeft: row.depth ? `${row.depth * 10}px` : '0' }"
      >
        <Folder
          class="h-3 w-3 shrink-0 opacity-90"
          :class="tone === 'staged' ? 'text-violet-500/80' : 'text-amber-600/90 dark:text-amber-400/90'"
          aria-hidden="true"
        />
        {{ row.name }}/
      </div>
      <button
        v-else
        type="button"
        class="flex w-full items-center gap-1 rounded px-0.5 py-0.5 text-left text-[10px] hover:bg-white/5"
        :style="{ paddingLeft: row.depth ? `${row.depth * 10}px` : '0' }"
        @click="onPickFile(row.file.path, row.file.group)"
        @contextmenu.prevent.stop="onRowContext($event, row.file.path, row.file.group)"
      >
        <File
          class="h-3 w-3 shrink-0 opacity-90"
          :class="
            tone === 'staged'
              ? 'text-violet-500 dark:text-violet-400'
              : 'text-amber-500 dark:text-amber-400/80'
          "
          aria-hidden="true"
        />
        <span class="shrink-0 font-mono text-[9px] text-neutral-500">{{ row.file.label }}</span>
        <span class="min-w-0 truncate text-neutral-700 dark:text-neutral-300">{{ row.file.path }}</span>
      </button>
    </li>
  </ul>
  <GkContextMenu
    :open="ctxOpen"
    :x="ctxX"
    :y="ctxY"
    :items="ctxItems"
    @close="ctxOpen = false"
    @select="onCtxSelect"
  />
</template>
