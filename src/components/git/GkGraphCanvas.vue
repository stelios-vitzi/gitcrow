<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { graphCommits, selectCommitView, selectedCommitId } from "../../stores/repoWorkspace";
import CommitGraphView from "./CommitGraphView.vue";

const { t } = useI18n();

function onSelect(oid: string) {
  void selectCommitView(oid);
}
</script>

<template>
  <section
    class="flex min-h-0 min-w-0 flex-1 flex-col border-r border-zinc-200 bg-white dark:border-white/10 dark:bg-[#14171e]"
  >
    <header
      class="flex h-9 shrink-0 items-center border-b border-zinc-200 px-3 text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:border-white/10 dark:text-neutral-500"
    >
      {{ t("git.graphTitle") }}
    </header>
    <div class="flex min-h-0 flex-1 flex-col p-2">
      <CommitGraphView
        :commits="graphCommits"
        :selected-id="selectedCommitId"
        @select="onSelect"
      />
    </div>
  </section>
</template>
