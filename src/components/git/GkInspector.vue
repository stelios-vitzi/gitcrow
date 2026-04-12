<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  centerMode,
  commitPatchText,
  diffStaged,
  diffText,
  preview,
  selectedCommitId,
  selectedPath,
  selectFileForDiff,
} from "../../stores/repoWorkspace";

const { t } = useI18n();

const commitShort = computed(() =>
  selectedCommitId.value ? selectedCommitId.value.slice(0, 7) : "",
);

async function setDiffMode(staged: boolean) {
  if (!selectedPath.value) return;
  await selectFileForDiff(selectedPath.value, staged);
}
</script>

<template>
  <section
    class="flex h-full min-h-0 w-[min(100%,420px)] shrink-0 flex-col bg-zinc-50 text-zinc-900 dark:bg-[#1a1f2a] dark:text-neutral-100"
  >
    <div
      class="flex h-9 shrink-0 items-center gap-2 border-b border-zinc-200 px-3 dark:border-white/10"
    >
      <span class="text-[11px] font-semibold uppercase tracking-wider text-zinc-500 dark:text-neutral-500">
        <template v-if="centerMode === 'diff'">{{ t("git.centerDiff") }}</template>
        <template v-else-if="centerMode === 'commit'">{{ t("git.centerCommit") }}</template>
        <template v-else>{{ t("git.centerPreview") }}</template>
      </span>
      <span
        v-if="centerMode === 'commit' && commitShort"
        class="rounded bg-violet-200/80 px-1.5 py-0.5 font-mono text-[11px] text-violet-900 dark:bg-white/10 dark:text-violet-300"
        >{{ commitShort }}</span
      >
      <template v-if="centerMode === 'diff' && selectedPath">
        <div class="ml-auto flex items-center gap-0.5 rounded-md bg-zinc-200/80 p-0.5 dark:bg-white/5">
          <button
            type="button"
            class="rounded px-2 py-1 text-[11px] font-medium"
            :class="
              !diffStaged
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-zinc-500 dark:text-neutral-400'
            "
            @click="setDiffMode(false)"
          >
            {{ t("git.diffWorkdir") }}
          </button>
          <button
            type="button"
            class="rounded px-2 py-1 text-[11px] font-medium"
            :class="
              diffStaged
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-zinc-500 dark:text-neutral-400'
            "
            @click="setDiffMode(true)"
          >
            {{ t("git.diffStaged") }}
          </button>
        </div>
      </template>
    </div>
    <div class="min-h-0 flex-1 overflow-auto p-3">
      <p
        v-if="(centerMode === 'preview' || centerMode === 'diff') && !selectedPath"
        class="rounded-lg border border-dashed border-zinc-300 bg-zinc-100/50 px-4 py-12 text-center text-xs text-zinc-500 dark:border-white/10 dark:bg-white/[0.02] dark:text-neutral-500"
      >
        {{ t("git.noFileSelected") }}
      </p>
      <p
        v-else-if="centerMode === 'commit' && !selectedCommitId"
        class="rounded-lg border border-dashed border-zinc-300 bg-zinc-100/50 px-4 py-12 text-center text-xs text-zinc-500 dark:border-white/10 dark:bg-white/[0.02] dark:text-neutral-500"
      >
        {{ t("git.selectCommitHint") }}
      </p>
      <template v-else-if="centerMode === 'diff' && selectedPath">
        <pre
          class="font-mono text-[12px] leading-relaxed text-zinc-800 selection:bg-violet-500/20 dark:text-neutral-200"
          >{{ diffText || "—" }}</pre
        >
      </template>
      <template v-else-if="centerMode === 'preview' && preview">
        <p class="mb-2 text-[11px] text-zinc-500 dark:text-neutral-500">
          {{ t("git.previewSource", { source: preview.source }) }}
        </p>
        <pre
          class="font-mono text-[12px] leading-relaxed text-zinc-800 selection:bg-violet-500/20 dark:text-neutral-200"
          >{{ preview.text }}</pre
        >
      </template>
      <template v-else-if="centerMode === 'commit'">
        <pre
          v-if="commitPatchText"
          class="font-mono text-[12px] leading-relaxed text-zinc-800 selection:bg-violet-500/20 dark:text-neutral-200"
          >{{ commitPatchText }}</pre
        >
        <p v-else class="text-xs text-zinc-500 dark:text-neutral-500">{{ t("git.commitEmptyPatch") }}</p>
      </template>
    </div>
  </section>
</template>
