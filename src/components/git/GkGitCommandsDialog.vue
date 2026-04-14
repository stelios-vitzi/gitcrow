<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { shellModals } from "../../stores/shellUi";

const { t } = useI18n();

function close() {
  shellModals.gitCommands = false;
}

const lines = computed(() => [
  "git status",
  "git add <paths...>",
  "git reset <paths...>",
  "git commit -m <subject>",
  "git checkout <branch>",
  "git checkout --detach <commit>",
  "git branch <name> <commit>",
  "git branch -d <name>",
  "git branch -m <old> <new>",
  "git merge <commit>",
  "git cherry-pick <commit>",
  "git rebase <onto>",
  "git fetch",
  "git pull",
  "git push",
  "git diff [--staged] [<path>]",
  "git show <commit>",
  "git ls-tree -r --name-only HEAD",
  "git apply --cached [--reverse] -",
]);
</script>

<template>
  <Teleport to="body">
    <div
      v-if="shellModals.gitCommands"
      class="fixed inset-0 z-[130] flex items-center justify-center bg-black/55 p-4"
      role="dialog"
      aria-modal="true"
      :aria-label="t('gk.gitCommandsTitle')"
      @click.self="close"
    >
      <div
        class="w-full max-w-2xl rounded-xl border border-zinc-200 bg-white p-5 shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
      >
        <div class="mb-3 flex items-center justify-between">
          <h2 class="text-sm font-semibold text-zinc-900 dark:text-neutral-100">
            {{ t("gk.gitCommandsTitle") }}
          </h2>
          <button
            type="button"
            class="rounded-md px-2 py-1 text-xs text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
            @click="close"
          >
            {{ t("windowPrefs.close") }}
          </button>
        </div>
        <pre
          class="max-h-[65vh] overflow-auto rounded-lg border border-zinc-200 bg-zinc-950 p-3 text-[12px] leading-6 text-zinc-100 dark:border-white/10"
        ><code>{{ lines.join("\n") }}</code></pre>
      </div>
    </div>
  </Teleport>
</template>
