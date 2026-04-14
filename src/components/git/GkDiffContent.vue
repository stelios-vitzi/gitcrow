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
import { highlightCodeToHtml, inferLanguageFromPath } from "../../utils/codeHighlight";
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
const diffLanguage = computed(() => {
  const inferred = inferLanguageFromPath(props.filePath);
  if (!inferred) return null;
  return inferred;
});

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
    "border-transparent bg-[#1e1e1e] text-[#d4d4d4]":
      line.kind === "context",
    "border-[#c98f8f] bg-[#3a2626] text-[#f1dede]":
      line.kind === "remove",
    "border-[#8dbf97] bg-[#22342a] text-[#dff0e2]":
      line.kind === "add",
  };
}

function highlightLine(raw: string): string {
  return highlightCodeToHtml(raw, diffLanguage.value);
}
</script>

<template>
  <div class="overflow-auto rounded-md border border-[#3c3c3c] bg-[#1e1e1e] font-mono text-[12px] leading-snug">
    <template v-if="useHunkUi">
      <div
        v-for="group in hunkLineGroups"
        :key="group.hunkIndex"
        class="group/hunk relative mb-1.5 rounded-md border border-transparent transition-colors hover:border-[#3c3c3c]"
      >
        <button
          type="button"
          class="absolute right-1 top-1 z-10 rounded border border-[#3c3c3c] bg-[#252526] px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-[#d4d4d4] opacity-0 shadow-sm transition-opacity hover:bg-[#2d2d2d] group-hover/hunk:opacity-100"
          :title="diffStaged ? t('git.unstageHunk') : t('git.stageHunk')"
          @click="applyHunk(group.hunkIndex)"
        >
          {{ diffStaged ? t("git.unstageHunk") : t("git.stageHunk") }}
        </button>
        <div
          v-for="(line, i) in group.lines"
          :key="group.hunkIndex + '-' + i"
          class="grid grid-cols-[56px_56px_minmax(0,1fr)] border-l-2 py-0.5 pr-16"
          :class="lineClass(line)"
        >
          <span class="select-none border-r border-[#3c3c3c] px-2 text-right text-[#858585]">{{
            line.oldLine ?? ""
          }}</span>
          <span class="select-none border-r border-[#3c3c3c] px-2 text-right text-[#858585]">{{
            line.newLine ?? ""
          }}</span>
          <span class="hljs whitespace-pre break-all pr-1" v-html="highlightLine(line.text)" />
        </div>
      </div>
    </template>
    <template v-else>
      <div
        v-for="(line, i) in flatLines"
        :key="'f-' + i"
        class="grid grid-cols-[56px_56px_minmax(0,1fr)] border-l-2 py-0.5 pr-1"
        :class="lineClass(line)"
      >
        <span class="select-none border-r border-[#3c3c3c] px-2 text-right text-[#858585]">{{ line.oldLine ?? "" }}</span>
        <span class="select-none border-r border-[#3c3c3c] px-2 text-right text-[#858585]">{{ line.newLine ?? "" }}</span>
        <span class="hljs whitespace-pre break-all pr-1" v-html="highlightLine(line.text)" />
      </div>
    </template>
    <p v-if="!flatLines.length" class="text-xs text-[#858585]">—</p>
  </div>
</template>
<style scoped></style>
