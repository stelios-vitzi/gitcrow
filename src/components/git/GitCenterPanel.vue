<script setup lang="ts">
import { useI18n } from "vue-i18n";
import {
  centerMode,
  diffStaged,
  diffText,
  preview,
  selectedPath,
  selectFileForDiff,
} from "../../stores/repoWorkspace";

const { t } = useI18n();

async function setDiffMode(staged: boolean) {
  if (!selectedPath.value) return;
  await selectFileForDiff(selectedPath.value, staged);
}
</script>

<template>
  <section
    class="flex h-full min-h-0 min-w-0 flex-1 flex-col border-r border-neutral-200/80 dark:border-neutral-800/80"
  >
    <div
      class="flex shrink-0 items-center gap-2 border-b border-neutral-200/80 px-3 py-2 dark:border-neutral-800/80"
    >
      <span class="text-xs font-medium uppercase tracking-wide text-neutral-500">
        {{
          centerMode === "diff" ? t("git.centerDiff") : t("git.centerPreview")
        }}
      </span>
      <template v-if="centerMode === 'diff' && selectedPath">
        <button
          type="button"
          class="rounded px-2 py-0.5 text-xs"
          :class="
            !diffStaged
              ? 'bg-neutral-200 dark:bg-neutral-800'
              : 'text-neutral-500 hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60'
          "
          @click="setDiffMode(false)"
        >
          {{ t("git.diffWorkdir") }}
        </button>
        <button
          type="button"
          class="rounded px-2 py-0.5 text-xs"
          :class="
            diffStaged
              ? 'bg-neutral-200 dark:bg-neutral-800'
              : 'text-neutral-500 hover:bg-neutral-200/60 dark:hover:bg-neutral-800/60'
          "
          @click="setDiffMode(true)"
        >
          {{ t("git.diffStaged") }}
        </button>
      </template>
    </div>
    <div class="min-h-0 flex-1 overflow-auto p-3">
      <p v-if="!selectedPath" class="text-sm text-neutral-500">
        {{ t("git.noFileSelected") }}
      </p>
      <template v-else-if="centerMode === 'diff'">
        <pre
          class="whitespace-pre-wrap break-all font-mono text-xs leading-relaxed text-neutral-800 dark:text-neutral-200"
        >{{ diffText || "—" }}</pre>
      </template>
      <template v-else-if="preview">
        <p class="mb-2 text-xs text-neutral-500">
          {{ t("git.previewSource", { source: preview.source }) }}
        </p>
        <pre
          class="whitespace-pre-wrap break-all font-mono text-xs leading-relaxed text-neutral-800 dark:text-neutral-200"
        >{{ preview.text }}</pre>
      </template>
    </div>
  </section>
</template>
