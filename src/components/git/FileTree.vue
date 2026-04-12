<script setup lang="ts">
import type { TreeNode } from "../../types/git";

withDefaults(
  defineProps<{
    nodes: TreeNode[];
    depth?: number;
  }>(),
  { depth: 0 },
);

const emit = defineEmits<{
  pick: [path: string];
}>();
</script>

<template>
  <ul class="space-y-0.5" :style="{ paddingLeft: depth ? '0.75rem' : '0' }">
    <li v-for="n in nodes" :key="n.path">
      <div v-if="n.kind === 'dir'" class="text-left">
        <span class="font-medium text-neutral-600 dark:text-neutral-400">{{ n.name }}/</span>
        <FileTree
          v-if="n.children?.length"
          :nodes="n.children"
          :depth="depth + 1"
          @pick="emit('pick', $event)"
        />
      </div>
      <button
        v-else
        type="button"
        class="block w-full truncate rounded px-1 py-0.5 text-left text-neutral-800 hover:bg-neutral-300/80 dark:text-neutral-200 dark:hover:bg-neutral-800"
        @click="emit('pick', n.path)"
      >
        {{ n.name }}
      </button>
    </li>
  </ul>
</template>
