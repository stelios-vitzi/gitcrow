<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  buildHunkApplyPatches,
  isBinaryDiffPatch,
  parseUnifiedDiffForDisplay,
  parseUnifiedDiffForDisplayWithHunks,
  type DiffDisplayLineWithHunk,
} from "../../utils/parseUnifiedDiff";
import { errorBanner, refresh, selectFileForDiff } from "../../stores/repoWorkspace";

const props = withDefaults(
  defineProps<{
    text: string;
    /** When set (e.g. file diff), enables per-hunk stage/unstage. Omit for read-only patches (e.g. commit view). */
    filePath?: string | null;
    /** true = viewing staged diff (index vs HEAD); unstage applies patch with reverse */
    diffStaged?: boolean;
  }>(),
  {
    filePath: null,
    diffStaged: false,
  },
);

const { t } = useI18n();

const hunkLineGroups = computed(() => {
  const lines = parseUnifiedDiffForDisplayWithHunks(props.text ?? "");
  const m = new Map<number, DiffDisplayLineWithHunk[]>();
  for (const ln of lines) {
    if (!m.has(ln.hunkIndex)) m.set(ln.hunkIndex, []);
    m.get(ln.hunkIndex)!.push(ln);
  }
  return [...m.entries()]
    .sort((a, b) => a[0] - b[0])
    .map(([hunkIndex, lines]) => ({ hunkIndex, lines }));
});

const applyPatches = computed(() => buildHunkApplyPatches(props.text ?? ""));

const useHunkUi = computed(() => {
  if (!props.filePath?.trim()) return false;
  if (isBinaryDiffPatch(props.text ?? "")) return false;
  const n = hunkLineGroups.value.length;
  if (n === 0) return false;
  return applyPatches.value.length === n;
});

const flatLines = computed(() => parseUnifiedDiffForDisplay(props.text ?? ""));

async function applyHunk(hunkIndex: number) {
  if (!props.filePath || !useHunkUi.value) return;
  const frag = applyPatches.value[hunkIndex];
  if (!frag?.trim()) return;
  errorBanner.value = "";
  try {
    await invoke("git_apply_patch_cached", {
      patch: frag,
      reverse: props.diffStaged,
    });
    await refresh();
    await selectFileForDiff(props.filePath, props.diffStaged);
  } catch (e) {
    errorBanner.value = String(e);
  }
}

function lineClass(line: { kind: string }) {
  return {
    "border-transparent text-zinc-700 dark:text-neutral-400": line.kind === "context",
    "border-red-500/90 bg-red-500/10 text-red-900 dark:border-red-400 dark:bg-red-950/50 dark:text-red-100":
      line.kind === "remove",
    "border-emerald-600/90 bg-emerald-500/10 text-emerald-900 dark:border-emerald-400 dark:bg-emerald-950/40 dark:text-emerald-100":
      line.kind === "add",
  };
}
</script>

<template>
  <div class="font-mono text-[12px] leading-snug">
    <template v-if="useHunkUi">
      <div
        v-for="group in hunkLineGroups"
        :key="group.hunkIndex"
        class="group/hunk relative mb-1.5 rounded-md border border-transparent transition-colors hover:border-zinc-300/90 dark:hover:border-white/15"
      >
        <button
          type="button"
          class="absolute right-1 top-1 z-10 rounded border border-zinc-300 bg-white/95 px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-zinc-700 opacity-0 shadow-sm transition-opacity hover:bg-zinc-50 group-hover/hunk:opacity-100 dark:border-white/15 dark:bg-[#252a33] dark:text-neutral-200 dark:hover:bg-white/10"
          :title="diffStaged ? t('git.unstageHunk') : t('git.stageHunk')"
          @click="applyHunk(group.hunkIndex)"
        >
          {{ diffStaged ? t("git.unstageHunk") : t("git.stageHunk") }}
        </button>
        <div
          v-for="(line, i) in group.lines"
          :key="group.hunkIndex + '-' + i"
          class="border-l-2 py-0.5 pl-2 pr-16 break-all whitespace-pre-wrap"
          :class="lineClass(line)"
        >
          {{ line.text }}
        </div>
      </div>
    </template>
    <template v-else>
      <div
        v-for="(line, i) in flatLines"
        :key="'f-' + i"
        class="border-l-2 py-0.5 pl-2 pr-1 break-all whitespace-pre-wrap"
        :class="lineClass(line)"
      >
        {{ line.text }}
      </div>
    </template>
    <p v-if="!flatLines.length" class="text-xs text-zinc-500 dark:text-neutral-500">—</p>
  </div>
</template>
