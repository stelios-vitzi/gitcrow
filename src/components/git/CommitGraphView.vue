<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { DOT_R, layoutCommitGraph, PAD_Y, ROW_H } from "../../git/commitGraphLayout";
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

function parseHexRgb(hex: string): { r: number; g: number; b: number } | null {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

/** Tinted pill + border from the same hex as the graph line/dot for this row. */
function branchRefPillStyle(lineColor: string): Record<string, string> {
  const rgb = parseHexRgb(lineColor);
  if (!rgb) return {};
  const { r, g, b } = rgb;
  return {
    backgroundColor: `rgba(${r},${g},${b},0.22)`,
    borderColor: `rgba(${r},${g},${b},0.55)`,
  };
}

/** Row shows the checked-out branch ref — tint list + graph strip to match branch line color. */
function rowHasCheckoutRef(n: { commit: GraphCommit }): boolean {
  if (!props.checkoutBranch?.trim()) return false;
  return n.commit.ref_names.some((r) => refMatchesCheckout(r));
}

function checkoutRowListBg(lineColor: string): Record<string, string> {
  const rgb = parseHexRgb(lineColor);
  if (!rgb) return {};
  const { r, g, b } = rgb;
  return {
    backgroundColor: `rgba(${r},${g},${b},0.1)`,
  };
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
      <rect
        v-for="n in layout.nodes"
        :key="'rowsel' + n.commit.id"
        v-show="selectedId === n.commit.id"
        x="0"
        :y="PAD_Y + n.row * ROW_H"
        :width="layout.graphInnerWidth"
        :height="ROW_H"
        fill="#8b5cf6"
        fill-opacity="0.16"
      />
      <rect
        v-for="n in layout.nodes"
        :key="'rowbg' + n.commit.id"
        v-show="rowHasCheckoutRef(n)"
        x="0"
        :y="PAD_Y + n.row * ROW_H"
        :width="layout.graphInnerWidth"
        :height="ROW_H"
        :fill="n.color"
        fill-opacity="0.11"
      />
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
        :stroke="n.color"
        stroke-opacity="0.55"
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
    <div
      class="flex min-w-0 flex-1 flex-col border-l border-zinc-200 dark:border-white/10"
      :style="{ paddingTop: PAD_Y + 'px', paddingBottom: PAD_Y + 'px' }"
    >
      <button
        v-for="n in layout.nodes"
        :key="n.commit.id"
        type="button"
        class="box-border flex w-full min-w-0 shrink-0 items-center gap-3 overflow-hidden border-b border-zinc-100 px-2 py-0 text-left transition-colors dark:border-white/5"
        :class="
          selectedId === n.commit.id
            ? 'bg-violet-100 ring-1 ring-inset ring-violet-400/50 dark:bg-violet-500/15 dark:ring-violet-500/40'
            : rowHasCheckoutRef(n)
              ? ''
              : 'hover:bg-zinc-50 dark:hover:bg-white/5'
        "
        :style="[
          { height: ROW_H + 'px' },
          selectedId !== n.commit.id && rowHasCheckoutRef(n) ? checkoutRowListBg(n.color) : {},
        ]"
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
              class="max-w-[9rem] shrink-0 truncate rounded border border-solid px-1.5 py-px font-mono text-[10px] text-zinc-900 dark:text-neutral-100"
              :class="
                refMatchesCheckout(r)
                  ? 'font-bold ring-1 ring-inset ring-violet-500/75 dark:ring-violet-400/55'
                  : 'font-medium'
              "
              :style="branchRefPillStyle(n.color)"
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
