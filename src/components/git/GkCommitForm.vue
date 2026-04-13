<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { submitCommit } from "../../stores/repoWorkspace";
import GkCommitAuthorBar from "./GkCommitAuthorBar.vue";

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
    class="shrink-0 border-t border-zinc-200/90 bg-zinc-50 px-2.5 py-2 dark:border-white/10 dark:bg-[#1a1f2a]"
  >
    <div class="flex flex-col gap-1.5">
      <GkCommitAuthorBar />
      <input
        id="gk-commit-subject"
        v-model="subject"
        type="text"
        class="input-app w-full py-1.5 text-[12px] leading-snug"
        :placeholder="t('git.commitSubject')"
        :aria-label="t('git.commitSubject')"
        autocomplete="off"
      />

      <textarea
        id="gk-commit-body"
        v-model="body"
        rows="2"
        class="input-app min-h-[2.75rem] w-full resize-y py-1.5 text-[12px] leading-snug"
        :placeholder="t('git.commitBody')"
        :aria-label="t('git.commitBody')"
      />

      <button
        type="button"
        class="w-full rounded-md bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white shadow-sm transition-colors hover:bg-emerald-500 disabled:cursor-not-allowed disabled:opacity-40 dark:bg-emerald-500 dark:hover:bg-emerald-400"
        :disabled="committing || !subject.trim()"
        :aria-label="t('git.commitRun')"
        @click="onCommit"
      >
        {{ t("git.commitRun") }}
      </button>
    </div>
  </div>
</template>
