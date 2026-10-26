<script setup lang="ts">
import type { Commit } from '../types/bindings'
import { layoutGraph } from '../utils/graph'
const props = defineProps<{
  commits: Commit[]
  selected: string
  loading: boolean
  hasMore: boolean
  compact: boolean
}>()
const emit = defineEmits<{ select: [commit: Commit]; checkout: [commit: Commit]; more: [] }>()
const graph = computed(() => layoutGraph(props.commits))
const laneStep = computed(() =>
  Math.min(17, 84 / graph.value.reduce((width, row) => Math.max(width, row.width), 1)),
)
const rowHeight = computed(() => (props.compact ? 34 : 42))
const scrollTop = ref(0)
const viewport = ref<HTMLElement>()
const viewportHeight = ref(500)
const start = computed(() => Math.max(0, Math.floor(scrollTop.value / rowHeight.value) - 8))
const end = computed(() =>
  Math.min(
    props.commits.length,
    start.value + Math.ceil(viewportHeight.value / rowHeight.value) + 16,
  ),
)
const visible = computed(() =>
  props.commits.slice(start.value, end.value).map((commit, index) => ({
    commit,
    index: index + start.value,
    graph: graph.value[index + start.value]!,
  })),
)
let observer: ResizeObserver | undefined
onMounted(() => {
  observer = new ResizeObserver((e) => {
    viewportHeight.value = e[0]?.contentRect.height ?? 500
  })
  if (viewport.value) observer.observe(viewport.value)
})
onBeforeUnmount(() => observer?.disconnect())
function scroll(event: Event) {
  const el = event.target as HTMLElement
  scrollTop.value = el.scrollTop
  if (el.scrollTop + el.clientHeight >= el.scrollHeight - 250) emit('more')
}
async function navigate(event: KeyboardEvent, index: number) {
  const next = event.key === 'ArrowDown' ? index + 1 : event.key === 'ArrowUp' ? index - 1 : -1
  if (next >= 0 && props.commits[next]) {
    event.preventDefault()
    emit('select', props.commits[next]!)
    viewport.value?.scrollTo({
      top: Math.max(0, next * rowHeight.value - viewportHeight.value / 2),
    })
    await nextTick()
    viewport.value
      ?.querySelector<HTMLButtonElement>(`[data-oid="${props.commits[next]!.oid}"]`)
      ?.focus({ preventScroll: true })
  }
}
const date = (value: string) =>
  new Date(value).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })
</script>
<template>
  <div class="history-table">
    <div class="history-head">
      <span>Graph</span><span>Commit message</span><span>Author</span><span>Commit</span
      ><span>Date</span>
    </div>
    <div
      ref="viewport"
      class="history-scroll"
      role="listbox"
      aria-label="Commit history"
      @scroll="scroll"
    >
      <div v-if="!commits.length" class="viewer-empty">
        {{
          loading ? 'Reading history…' : 'No commits to show. Make a commit or adjust your search.'
        }}
      </div>
      <div :style="{ height: `${commits.length * rowHeight}px`, position: 'relative' }">
        <button
          v-for="row in visible"
          :key="row.commit.oid"
          role="option"
          :data-oid="row.commit.oid"
          :tabindex="selected === row.commit.oid || (!selected && row.index === 0) ? 0 : -1"
          :aria-selected="selected === row.commit.oid"
          :class="['commit-row', { selected: selected === row.commit.oid }]"
          :style="{ top: `${row.index * rowHeight}px`, height: `${rowHeight}px` }"
          @click="emit('select', row.commit)"
          @dblclick="emit('checkout', row.commit)"
          title="Click to inspect · Double-click to check out commit (detached HEAD)"
          @keydown="navigate($event, row.index)"
        >
          <svg class="commit-graph" :viewBox="`0 0 110 ${rowHeight}`" aria-hidden="true">
            <path
              v-for="(edge, i) in row.graph.edges"
              :key="i"
              :d="`M ${14 + edge.from * laneStep} 0 L ${14 + edge.from * laneStep} ${rowHeight / 2} C ${14 + edge.from * laneStep} ${rowHeight * 0.8}, ${14 + edge.to * laneStep} ${rowHeight * 0.8}, ${14 + edge.to * laneStep} ${rowHeight}`"
              :stroke="edge.color"
              fill="none"
              stroke-width="1.7"
            />
            <circle
              :cx="14 + row.graph.lane * laneStep"
              :cy="rowHeight / 2"
              r="4"
              :fill="row.graph.color"
              stroke="var(--pane)"
              stroke-width="2"
            />
          </svg>
          <span class="commit-subject"
            ><span v-if="row.commit.refs" class="ref-label" :title="row.commit.refs">{{
              row.commit.refs.replace('HEAD -> ', '').split(',')[0]
            }}</span
            >{{ row.commit.subject }}</span
          ><span class="muted truncate">{{ row.commit.author }}</span
          ><span class="hash">{{ row.commit.oid.slice(0, 7) }}</span
          ><span class="muted">{{ date(row.commit.date) }}</span>
        </button>
      </div>
      <button v-if="hasMore" class="load-more" :disabled="loading" @click="emit('more')">
        {{ loading ? 'Loading…' : 'Load more commits' }}
      </button>
    </div>
  </div>
</template>
