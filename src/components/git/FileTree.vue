<script setup lang="ts">
import { File, Folder } from "lucide-vue-next";
import type { TreeNode } from "../../types/git";
import FileTree from "./FileTree.vue";

withDefaults(
  defineProps<{
    nodes: TreeNode[];
    depth?: number;
  }>(),
  { depth: 0 },
);

const emit = defineEmits<{
  pick: [path: string];
  /** Right-click on a tracked file row */
  fileContext: [path: string, ev: MouseEvent];
}>();
</script>

<template>
  <ul class="space-y-0.5" :style="{ paddingLeft: depth ? '0.65rem' : '0' }">
    <li v-for="n in nodes" :key="n.path">
      <div v-if="n.kind === 'dir'" class="text-left">
        <span
          class="inline-flex items-center gap-1 text-[11px] font-medium text-neutral-600 dark:text-neutral-400"
        >
          <Folder class="h-3.5 w-3.5 shrink-0 text-amber-600/85 dark:text-amber-400/80" aria-hidden="true" />
          {{ n.name }}/
        </span>
        <FileTree
          v-if="n.children?.length"
          :nodes="n.children"
          :depth="depth + 1"
          @pick="emit('pick', $event)"
          @file-context="(p, e) => emit('fileContext', p, e)"
        />
      </div>
      <button
        v-else
        type="button"
        class="flex w-full items-center gap-1 truncate rounded px-1 py-0.5 text-left text-[11px] text-zinc-800 hover:bg-zinc-200/90 dark:text-neutral-200 dark:hover:bg-neutral-800"
        @click="emit('pick', n.path)"
        @contextmenu.prevent.stop="emit('fileContext', n.path, $event)"
      >
        <File class="h-3.5 w-3.5 shrink-0 text-sky-500/90 dark:text-sky-400/90" aria-hidden="true" />
        <span class="min-w-0 truncate">{{ n.name }}</span>
      </button>
    </li>
  </ul>
</template>
