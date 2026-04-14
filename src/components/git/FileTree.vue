<script setup lang="ts">
import {
  ChevronDown,
  ChevronRight,
  Folder,
} from "lucide-vue-next";
import { ref } from "vue";
import type { TreeNode } from "../../types/git";
import GkFileTypeIcon from "./GkFileTypeIcon.vue";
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
  /** Right-click on file/folder row */
  nodeContext: [node: TreeNode, ev: MouseEvent];
}>();

const openMap = ref<Record<string, boolean>>({});

function dirOpen(n: TreeNode): boolean {
  const saved = openMap.value[n.path];
  if (typeof saved === "boolean") return saved;
  return true;
}

function toggleDir(n: TreeNode) {
  openMap.value = {
    ...openMap.value,
    [n.path]: !dirOpen(n),
  };
}

</script>

<template>
  <ul class="space-y-0.5">
    <li v-for="n in nodes" :key="n.path">
      <div v-if="n.kind === 'dir'" class="text-left">
        <button
          type="button"
          class="inline-flex w-full items-center gap-1 rounded py-0.5 text-left text-[11px] font-medium text-neutral-600 hover:bg-zinc-200/80 dark:text-neutral-400 dark:hover:bg-white/10"
          :style="{ paddingLeft: `${0.45 + depth * 0.95}rem`, paddingRight: '0.25rem' }"
          @click="toggleDir(n)"
          @contextmenu.prevent.stop="emit('nodeContext', n, $event)"
        >
          <ChevronDown v-if="dirOpen(n)" class="h-3 w-3 shrink-0 opacity-80" />
          <ChevronRight v-else class="h-3 w-3 shrink-0 opacity-80" />
          <Folder class="h-3.5 w-3.5 shrink-0 text-amber-600/85 dark:text-amber-400/80" aria-hidden="true" />
          {{ n.name }}/
        </button>
        <FileTree
          v-if="n.children?.length && dirOpen(n)"
          :nodes="n.children"
          :depth="depth + 1"
          @pick="emit('pick', $event)"
          @node-context="(node, e) => emit('nodeContext', node, e)"
        />
      </div>
      <button
        v-else
        type="button"
        class="flex w-full items-center gap-1 truncate rounded py-0.5 text-left text-[11px] text-zinc-800 hover:bg-zinc-200/90 dark:text-neutral-200 dark:hover:bg-neutral-800"
        :style="{ paddingLeft: `${0.7 + depth * 0.95}rem`, paddingRight: '0.25rem' }"
        @click="emit('pick', n.path)"
        @contextmenu.prevent.stop="emit('nodeContext', n, $event)"
      >
        <GkFileTypeIcon :path="n.path" compact />
        <span class="min-w-0 truncate">{{ n.name }}</span>
      </button>
    </li>
  </ul>
</template>
