<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { DOT_R, layoutCommitGraph, ROW_H } from "../../git/commitGraphLayout";
import type { GraphCommit } from "../../types/git";

const props = withDefaults(
  defineProps<{
    commits: GraphCommit[];
    selectedId: string | null;
    /** Full OIDs of local commits not yet on upstream (`@{u}..HEAD`). */
    unpushedIds?: string[];
  }>(),
  { unpushedIds: () => [] },
);

const emit = defineEmits<{
  select: [oid: string];
  openContext: [oid: string, ev: MouseEvent];
}>();

const { t } = useI18n();

const layout = computed(() => layoutCommitGraph(props.commits));

const unpushedSet = computed(() => new Set(props.unpushedIds ?? []));

function shortId(id: string) {
  return id.slice(0, 7);
}

function formatTime(sec: number) {
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "short",
    timeStyle: "short",
  }).format(new Date(sec * 1000));
}
</script>

<template>
  <div
    v-if="!commits.length"
    class="rounded-md bg-zinc-200/50 px-2 py-6 text-center text-xs text-zinc-500 dark:bg-black/20 dark:text-neutral-500"
  >
    {{ t("git.graphEmpty") }}
  </div>
  <div
    v-else
    class="flex h-full min-h-0 min-w-0 flex-1 overflow-auto rounded-md border border-zinc-200 bg-white dark:border-white/10 dark:bg-[#14171e]"
  >
    <svg
      class="shrink-0 text-zinc-900 dark:text-neutral-900"
      :width="layout.graphInnerWidth"
      :height="layout.svgHeight"
      :aria-label="t('git.graphTitle')"
    >
      <path
        v-for="(e, ei) in layout.edges"
        :key="'e' + ei"
        :d="e.d"
        fill="none"
        :stroke="e.stroke"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        opacity="0.85"
      />
      <circle
        v-for="n in layout.nodes"
        :key="'u' + n.commit.id"
        v-show="unpushedSet.has(n.commit.id)"
        :cx="n.cx"
        :cy="n.cy"
        :r="DOT_R + 4"
        fill="none"
        stroke="#f97316"
        stroke-width="2"
        opacity="0.95"
      />
      <circle
        v-for="n in layout.nodes"
        :key="'d' + n.commit.id"
        :cx="n.cx"
        :cy="n.cy"
        :r="DOT_R"
        :fill="n.color"
        stroke="rgba(0,0,0,0.5)"
        stroke-width="1"
      />
    </svg>
    <div class="flex min-w-0 flex-1 flex-col border-l border-zinc-200 dark:border-white/10">
      <button
        v-for="n in layout.nodes"
        :key="n.commit.id"
        type="button"
        class="flex min-h-[30px] shrink-0 flex-col justify-center gap-0.5 border-b border-zinc-100 px-2 py-1 text-left transition-colors dark:border-white/5"
        :class="
          selectedId === n.commit.id
            ? 'bg-violet-100 ring-1 ring-inset ring-violet-400/50 dark:bg-violet-500/15 dark:ring-violet-500/40'
            : 'hover:bg-zinc-50 dark:hover:bg-white/5'
        "
        :style="{ minHeight: ROW_H + 'px' }"
        @click="emit('select', n.commit.id)"
        @contextmenu.prevent.stop="emit('openContext', n.commit.id, $event)"
      >
        <span class="truncate text-[13px] font-medium leading-tight text-zinc-900 dark:text-neutral-100">{{
          n.commit.summary || "(no message)"
        }}</span>
        <span class="flex items-center gap-2 text-[11px] text-zinc-500 dark:text-neutral-500">
          <span class="inline-flex items-center gap-1 font-mono">
            {{ shortId(n.commit.id) }}
            <span
              v-if="unpushedSet.has(n.commit.id)"
              class="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-orange-500"
              :title="t('git.unpushedLocal')"
            />
          </span>
          <span class="truncate">{{ n.commit.author }}</span>
          <span class="shrink-0 opacity-80">{{ formatTime(n.commit.time_unix) }}</span>
        </span>
      </button>
    </div>
  </div>
</template>
