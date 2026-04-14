<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { shellModals } from "../../stores/shellUi";

const { t } = useI18n();

function close() {
  shellModals.gitCommands = false;
}

const items = computed(() => [
  "status",
  "add",
  "reset",
  "commit",
  "checkoutBranch",
  "checkoutDetached",
  "branchCreate",
  "branchDelete",
  "branchRename",
  "merge",
  "cherryPick",
  "rebase",
  "fetch",
  "pull",
  "push",
  "diff",
  "show",
  "lsTree",
  "applyCached",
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
        <p class="mb-3 text-xs text-zinc-500 dark:text-neutral-400">
          {{ t("gk.gitCommandsHint") }}
        </p>
        <div class="max-h-[65vh] space-y-2 overflow-auto rounded-lg border border-zinc-200 bg-zinc-950 p-2 dark:border-white/10">
          <details
            v-for="id in items"
            :key="id"
            class="rounded-md border border-zinc-700/70 bg-zinc-900/80"
          >
            <summary class="cursor-pointer select-none px-3 py-2 font-mono text-[12px] text-zinc-100">
              {{ t(`gk.gitCommands.${id}.cmd`) }}
            </summary>
            <div class="border-t border-zinc-700/70 px-3 py-2">
              <p class="font-mono text-[12px] text-emerald-300">
                {{ t(`gk.gitCommands.${id}.example`) }}
              </p>
              <p class="mt-1 text-[11px] text-zinc-300">
                {{ t(`gk.gitCommands.${id}.desc`) }}
              </p>
            </div>
          </details>
        </div>
      </div>
    </div>
  </Teleport>
</template>
