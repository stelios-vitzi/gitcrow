<script setup lang="ts">
import { Check, ChevronRight, FileCode2, Folder, GitBranch, GitFork, Tag } from '@lucide/vue'
import type { PathNode } from '../utils/tree'
withDefaults(
  defineProps<{
    nodes: PathNode[]
    kind: 'file' | 'local' | 'remote' | 'tag'
    selected?: string
    disabled?: boolean
    depth?: number
  }>(),
  { depth: 0, selected: '', disabled: false },
)
defineEmits<{ select: [key: string] }>()
</script>
<template>
  <template v-for="node in nodes" :key="node.path">
    <details v-if="node.children.length" open class="repository-folder">
      <summary :style="{ paddingLeft: `${14 + depth * 14}px` }" :title="node.path">
        <ChevronRight :size="12" class="folder-chevron" /><Folder :size="14" />
        <span class="truncate">{{ node.name }}/</span>
      </summary>
      <RepositoryTree
        :nodes="node.children"
        :kind="kind"
        :selected="selected"
        :disabled="disabled"
        :depth="depth + 1"
        @select="$emit('select', $event)"
      />
    </details>
    <button
      v-else-if="node.entry"
      :class="[
        kind === 'file' ? 'tree-file' : 'branch-item',
        {
          current: node.entry.current,
          active: selected === node.entry.key,
          remote: kind === 'remote',
        },
      ]"
      :style="{ paddingLeft: `${14 + depth * 14}px` }"
      :data-file-path="kind === 'file' ? node.entry.key : undefined"
      :data-branch="kind !== 'file' ? node.entry.key : undefined"
      :disabled="disabled"
      :title="node.entry.path"
      @click="$emit('select', node.entry.key)"
    >
      <FileCode2 v-if="kind === 'file'" :size="14" /><GitFork
        v-else-if="kind === 'remote'"
        :size="14"
      /><Tag v-else-if="kind === 'tag'" :size="14" /><GitBranch v-else :size="14" />
      <span class="truncate">{{ node.name }}</span
      ><Check v-if="node.entry.current" :size="13" />
    </button>
  </template>
</template>
