<script setup lang="ts">
import type { Diff } from '../types/bindings'
import { languageForPath } from '../utils/language'
import { diffLines } from '../utils/graph'
const props = defineProps<{
  diff: Diff
  path: string
  split: boolean
  canStage: boolean
  staged: boolean
}>()
defineEmits<{ hunk: [index: number] }>()
const tokens = ref<Record<number, string>>({})
let worker: Worker | undefined
let sequence = 0
const parsed = computed(() => diffLines(props.diff.text))
const lines = computed(() =>
  parsed.value.map((line, index) => ({ ...line, html: tokens.value[index] })),
)
function highlight() {
  tokens.value = {}
  const id = ++sequence
  const before: number[] = [],
    after: number[] = []
  parsed.value.forEach((line, index) => {
    if (line.kind === 'context' || line.kind === 'remove') before.push(index)
    if (line.kind === 'context' || line.kind === 'add') after.push(index)
  })
  if (!worker || props.diff.binary) return
  worker.onmessage = (event) => {
    if (id !== sequence || !event.data.lines || ![id * 2, id * 2 + 1].includes(event.data.id))
      return
    const indices = event.data.id === id * 2 ? before : after
    const next = { ...tokens.value }
    indices.forEach((index, i) => {
      next[index] = event.data.lines[i] ?? ''
    })
    tokens.value = next
  }
  for (const [offset, indices] of [before, after].entries())
    worker.postMessage({
      id: id * 2 + offset,
      text: indices.map((i) => parsed.value[i]!.text).join('\n'),
      lang: languageForPath(props.path),
    })
}
onMounted(() => {
  worker = new Worker(new URL('../workers/highlight.ts', import.meta.url), { type: 'module' })
  highlight()
})
watch(() => [props.diff.text, props.path], highlight)
onBeforeUnmount(() => worker?.terminate())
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
          ><code v-if="row.left?.html" v-html="row.left.html" /><code v-else>{{
            row.left?.text ?? ' '
          }}</code>
        </div>
        <div :class="['diff-line', row.right?.kind]">
          <span class="line-no">{{ row.right?.next }}</span
          ><code v-if="row.right?.html" v-html="row.right.html" /><code v-else>{{
            row.right?.text ?? ' '
          }}</code>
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
        ><code v-if="line.html" v-html="line.html" /><code v-else>{{ line.text || ' ' }}</code>
      </div>
    </div>
  </div>
</template>
