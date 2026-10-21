<script setup lang="ts">
import type { Diff } from '../types/bindings'
import { diffLines } from '../utils/graph'
const props = defineProps<{ diff: Diff; split: boolean; canStage: boolean; staged: boolean }>()
defineEmits<{ hunk: [index: number] }>()
const lines = computed(() => diffLines(props.diff.text))
const groups = computed(() => {
  if (!props.split) return []
  const rows: { left?: (typeof lines.value)[number]; right?: (typeof lines.value)[number] }[] = []
  let removed: typeof lines.value = []
  let added: typeof lines.value = []
  const flush = () => {
    for (let i = 0; i < Math.max(removed.length, added.length); i++)
      rows.push({ left: removed[i], right: added[i] })
    removed = []
    added = []
  }
  for (const line of lines.value) {
    if (line.kind === 'remove') {
      if (added.length) flush()
      removed.push(line)
    } else if (line.kind === 'add') added.push(line)
    else {
      flush()
      rows.push({ left: line, right: line })
    }
  }
  flush()
  return rows
})
</script>
<template>
  <div v-if="!diff.text" class="viewer-empty">No changes for this file.</div>
  <div v-else-if="diff.binary" class="viewer-empty">
    Binary file changed. Use whole-file staging.
  </div>
  <div v-else class="diff-view">
    <div v-if="canStage && diff.partial" class="hunk-actions">
      <button
        v-for="hunk in diff.hunks"
        :key="hunk.index"
        class="subtle small"
        @click="$emit('hunk', hunk.index)"
      >
        {{ staged ? 'Unstage' : 'Stage' }} hunk {{ hunk.index + 1 }}
      </button>
    </div>
    <div v-if="split" class="split-diff">
      <div v-for="(row, i) in groups" :key="i" class="split-row">
        <div :class="['diff-line', row.left?.kind]">
          <span class="line-no">{{ row.left?.old }}</span
          ><code>{{ row.left?.text ?? ' ' }}</code>
        </div>
        <div :class="['diff-line', row.right?.kind]">
          <span class="line-no">{{ row.right?.next }}</span
          ><code>{{ row.right?.text ?? ' ' }}</code>
        </div>
      </div>
    </div>
    <div v-else class="unified-diff">
      <div v-for="(line, i) in lines" :key="i" :class="['diff-line', line.kind]">
        <span class="line-no">{{ line.old }}</span
        ><span class="line-no">{{ line.next }}</span
        ><span class="line-mark">{{
          line.kind === 'add' ? '+' : line.kind === 'remove' ? '−' : ' '
        }}</span
        ><code>{{ line.text || ' ' }}</code>
      </div>
    </div>
  </div>
</template>
