<script setup lang="ts">
import GkChangeFileList from "./GkChangeFileList.vue";
import GkCommitForm from "./GkCommitForm.vue";
import GkInspector from "./GkInspector.vue";
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 flex-row bg-white dark:bg-[#14171e]">
    <div class="flex min-h-0 min-w-0 flex-1 flex-col divide-y divide-zinc-200 dark:divide-white/10">
      <div class="flex min-h-0 min-w-0 flex-1 flex-col">
        <GkChangeFileList variant="working" density="panel" />
      </div>
      <div class="flex min-h-0 min-w-0 flex-1 flex-col">
        <GkChangeFileList variant="staged" density="panel" />
      </div>
    </div>
    <div
      class="flex min-h-0 w-[min(100%,640px)] shrink-0 flex-col border-l border-zinc-200 bg-zinc-50 dark:border-white/10 dark:bg-[#1a1f2a]"
    >
      <GkInspector class="min-h-0 flex-1 !w-full max-w-none" />
      <GkCommitForm />
    </div>
  </div>
</template>
