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
    /** Current branch name (`status.branch`) — used to highlight that ref in the list only. */
    checkoutBranch?: string | null;
  }>(),
  { unpushedIds: () => [], checkoutBranch: null },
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

/** Matches `main` / `origin/main` when checkout is `main`. */
function refMatchesCheckout(refName: string): boolean {
  const b = props.checkoutBranch?.trim();
  if (!b) return false;
  if (refName === b) return true;
  const i = refName.lastIndexOf("/");
  if (i >= 0 && refName.slice(i + 1) === b) return true;
  return false;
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
        :key="'b' + n.commit.id"
        v-show="n.commit.ref_names.length > 0"
        :cx="n.cx"
        :cy="n.cy"
        :r="DOT_R + 3.5"
        fill="none"
        stroke="rgb(14 165 233 / 0.55)"
        stroke-width="1.5"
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
        class="flex w-full min-w-0 shrink-0 items-center gap-3 border-b border-zinc-100 px-2 py-0.5 text-left transition-colors dark:border-white/5"
        :class="
          selectedId === n.commit.id
            ? 'bg-violet-100 ring-1 ring-inset ring-violet-400/50 dark:bg-violet-500/15 dark:ring-violet-500/40'
            : 'hover:bg-zinc-50 dark:hover:bg-white/5'
        "
        :style="{ minHeight: ROW_H + 'px' }"
        @click="emit('select', n.commit.id)"
        @contextmenu.prevent.stop="emit('openContext', n.commit.id, $event)"
      >
        <div
          class="min-w-0 flex-1"
          :title="
            n.commit.ref_names.length
              ? t('git.graphBranchTipsTitle', { names: n.commit.ref_names.join(', ') })
              : undefined
          "
        >
          <div class="flex min-w-0 flex-wrap items-center gap-1">
            <span
              class="min-w-0 flex-1 truncate text-[13px] font-medium leading-snug text-zinc-900 dark:text-neutral-100"
              :title="n.commit.summary || undefined"
              >{{ n.commit.summary || "(no message)" }}</span
            >
            <span
              v-for="r in n.commit.ref_names"
              :key="r"
              class="max-w-[9rem] shrink-0 truncate rounded border px-1.5 py-px font-mono text-[10px] font-medium"
              :class="
                refMatchesCheckout(r)
                  ? 'border-violet-500/70 bg-violet-500/20 text-violet-950 ring-1 ring-inset ring-violet-400/50 dark:border-violet-400/60 dark:bg-violet-500/20 dark:text-violet-100 dark:ring-violet-400/35'
                  : 'border-sky-500/35 bg-sky-500/10 text-sky-900 dark:border-sky-500/35 dark:bg-sky-500/10 dark:text-sky-100'
              "
              :title="r"
              >{{ r }}</span
            >
          </div>
        </div>
        <!-- Fixed-width columns: same every row so alignment never depends on content length -->
        <div
          class="flex shrink-0 items-center gap-2 text-[11px] text-zinc-500 dark:text-neutral-500"
        >
          <span
            class="flex w-[5.75rem] flex-none items-center justify-start gap-1 overflow-hidden font-mono tabular-nums"
          >
            <span class="min-w-0 truncate">{{ shortId(n.commit.id) }}</span>
            <span
              v-if="unpushedSet.has(n.commit.id)"
              class="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-orange-500"
              :title="t('git.unpushedLocal')"
            />
          </span>
          <span
            class="w-[10rem] flex-none truncate text-left"
            :title="n.commit.author"
            >{{ n.commit.author }}</span
          >
          <span
            class="w-[11.5rem] flex-none truncate text-right tabular-nums opacity-90"
            :title="formatTime(n.commit.time_unix)"
            >{{ formatTime(n.commit.time_unix) }}</span
          >
        </div>
      </button>
    </div>
  </div>
</template>
