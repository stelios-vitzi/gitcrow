<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { submitCommit } from "../../stores/repoWorkspace";
import GkChangeFileList from "./GkChangeFileList.vue";

const { t } = useI18n();

const subject = ref("");
const body = ref("");
const committing = ref(false);

async function onCommit() {
  if (!subject.value.trim()) return;
  committing.value = true;
  try {
    await submitCommit(subject.value.trim(), body.value);
    subject.value = "";
    body.value = "";
  } finally {
    committing.value = false;
  }
}
</script>

<template>
  <div
    class="flex max-h-[min(40vh,360px)] min-h-[200px] shrink-0 flex-col border-t border-zinc-200 bg-zinc-100 dark:border-white/10 dark:bg-[#181c24]"
  >
    <header
      class="flex h-8 shrink-0 items-center border-b border-zinc-200 px-3 text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:border-white/10 dark:text-neutral-500"
    >
      {{ t("gk.stagingWorkbench") }}
    </header>

    <div class="flex min-h-0 flex-1 flex-col lg:flex-row">
      <div class="flex min-h-0 min-w-0 flex-1 divide-x divide-zinc-200 dark:divide-white/10">
        <GkChangeFileList variant="staged" density="bar" />
        <GkChangeFileList variant="working" density="bar" />
      </div>

      <div
        class="flex w-full shrink-0 flex-col gap-2 border-t border-zinc-200 bg-white p-3 dark:border-white/10 dark:bg-[#14171e] lg:w-[340px] lg:border-l lg:border-t-0"
      >
        <label class="block text-[10px] font-semibold uppercase tracking-wide text-neutral-500">{{
          t("git.commitSubject")
        }}</label>
        <input
          v-model="subject"
          type="text"
          class="input-app w-full"
          :placeholder="t('git.commitSubjectPlaceholder')"
        />
        <label class="block text-[10px] font-semibold uppercase tracking-wide text-neutral-500">{{
          t("git.commitBody")
        }}</label>
        <textarea
          v-model="body"
          rows="2"
          class="input-app min-h-[52px] w-full resize-none"
          :placeholder="t('git.commitBodyPlaceholder')"
        />
        <button
          type="button"
          class="mt-auto w-full rounded-md bg-emerald-600 px-3 py-2.5 text-sm font-semibold text-white shadow-sm transition-colors hover:bg-emerald-500 disabled:cursor-not-allowed disabled:opacity-40 dark:bg-emerald-500 dark:hover:bg-emerald-400"
          :disabled="committing || !subject.trim()"
          @click="onCommit"
        >
          {{ t("git.commitRun") }}
        </button>
      </div>
    </div>
  </div>
</template>
