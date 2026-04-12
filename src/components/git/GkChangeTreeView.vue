<script setup lang="ts">
import { File, Folder } from "lucide-vue-next";
import { computed } from "vue";
import type { ChangeTreeNode } from "../../utils/changePathsToTree";
import { flattenChangeTree } from "../../utils/changePathsToTree";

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

const rows = computed(() => flattenChangeTree(props.nodes));

function onPickFile(path: string, group: "staged" | "unstaged" | "untracked") {
  emit("pickFile", path, group);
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
</template>
