<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { status } from "../../stores/repoWorkspace";
import GkChangeFileList from "./GkChangeFileList.vue";

const { t } = useI18n();
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col overflow-hidden px-2 py-3">
    <header class="shrink-0 px-1">
      <h2 class="text-[11px] font-semibold uppercase tracking-wide text-neutral-500">
        {{ t("gk.changesPanelTitle") }}
      </h2>
      <p class="mt-1 text-[11px] leading-snug text-neutral-600 dark:text-neutral-500">
        {{ t("gk.changesPanelHint") }}
      </p>
    </header>

    <p v-if="!status" class="px-2 py-6 text-center text-[12px] text-neutral-500">
      {{ t("git.sectionEmpty") }}
    </p>
    <div v-else class="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden">
      <div class="flex min-h-0 min-h-[100px] flex-1 flex-col overflow-hidden">
        <GkChangeFileList variant="staged" density="panel" />
      </div>
      <div class="flex min-h-0 min-h-[100px] flex-1 flex-col overflow-hidden">
        <GkChangeFileList variant="working" density="panel" />
      </div>
    </div>
  </div>
</template>
