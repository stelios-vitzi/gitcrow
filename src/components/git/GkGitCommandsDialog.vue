<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { shellModals } from "../../stores/shellUi";

const { t } = useI18n();

function close() {
  shellModals.gitCommands = false;
}

type InfoTab = "commands" | "glossary";
const activeTab = ref<InfoTab>("commands");
const query = ref("");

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

const glossaryItems = computed(() => [
  "repository",
  "workingTree",
  "stage",
  "commit",
  "branch",
  "head",
  "checkout",
  "origin",
  "remote",
  "fetch",
  "pull",
  "push",
  "merge",
  "rebase",
  "tag",
  "submodule",
  "stash",
  "conflict",
]);

const filteredCommandItems = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return items.value;
  return items.value.filter((id) => {
    const cmd = t(`gk.gitCommands.${id}.cmd`).toLowerCase();
    const ex = t(`gk.gitCommands.${id}.example`).toLowerCase();
    const desc = t(`gk.gitCommands.${id}.desc`).toLowerCase();
    return cmd.includes(q) || ex.includes(q) || desc.includes(q);
  });
});

const filteredGlossaryItems = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return glossaryItems.value;
  return glossaryItems.value.filter((id) => {
    const term = t(`gk.gitGlossary.${id}.term`).toLowerCase();
    const desc = t(`gk.gitGlossary.${id}.desc`).toLowerCase();
    return term.includes(q) || desc.includes(q);
  });
});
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
        class="flex h-[78vh] w-full max-w-2xl flex-col rounded-xl border border-zinc-200 bg-white p-5 shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
      >
        <div class="mb-3 grid grid-cols-[1fr_auto_1fr] items-center gap-2">
          <h2 class="text-sm font-semibold text-zinc-900 dark:text-neutral-100">
            {{ t("gk.gitCommandsTitle") }}
          </h2>
          <input
            v-model="query"
            type="text"
            class="w-[320px] max-w-full rounded-md border border-zinc-300 bg-white px-2 py-1 text-xs text-zinc-800 outline-none ring-0 placeholder:text-zinc-400 focus:border-violet-400 dark:border-white/15 dark:bg-black/30 dark:text-neutral-100 dark:placeholder:text-neutral-500"
            :placeholder="t('gk.infoSearchPlaceholder')"
          />
          <button
            type="button"
            class="justify-self-end rounded-md px-2 py-1 text-xs text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
            @click="close"
          >
            {{ t("windowPrefs.close") }}
          </button>
        </div>
        <div class="mb-3 flex gap-1 rounded-lg border border-zinc-200 bg-zinc-100 p-1 dark:border-white/10 dark:bg-black/20">
          <button
            type="button"
            class="rounded-md px-2 py-1 text-xs font-medium transition-colors"
            :class="
              activeTab === 'commands'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-zinc-600 hover:bg-white/60 dark:text-neutral-300 dark:hover:bg-white/10'
            "
            @click="activeTab = 'commands'"
          >
            {{ t("gk.infoTabCommands") }}
          </button>
          <button
            type="button"
            class="rounded-md px-2 py-1 text-xs font-medium transition-colors"
            :class="
              activeTab === 'glossary'
                ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
                : 'text-zinc-600 hover:bg-white/60 dark:text-neutral-300 dark:hover:bg-white/10'
            "
            @click="activeTab = 'glossary'"
          >
            {{ t("gk.infoTabGlossary") }}
          </button>
        </div>

        <p class="mb-3 text-xs text-zinc-500 dark:text-neutral-400">
          {{ activeTab === "commands" ? t("gk.gitCommandsHint") : t("gk.gitGlossaryHint") }}
        </p>

        <div class="min-h-0 flex-1 space-y-2 overflow-auto rounded-lg border border-zinc-200 bg-zinc-950 p-2 dark:border-white/10">
          <template v-if="activeTab === 'commands'">
            <details
              v-for="id in filteredCommandItems"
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
          </template>

          <template v-else>
            <details
              v-for="id in filteredGlossaryItems"
              :key="id"
              class="rounded-md border border-zinc-700/70 bg-zinc-900/80"
            >
              <summary class="cursor-pointer select-none px-3 py-2 text-[12px] font-semibold text-zinc-100">
                {{ t(`gk.gitGlossary.${id}.term`) }}
              </summary>
              <div class="border-t border-zinc-700/70 px-3 py-2">
                <p class="text-[11px] text-zinc-300">
                  {{ t(`gk.gitGlossary.${id}.desc`) }}
                </p>
              </div>
            </details>
          </template>
        </div>
      </div>
    </div>
  </Teleport>
</template>
