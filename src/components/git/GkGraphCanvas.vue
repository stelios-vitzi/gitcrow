<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  cherryPickCommit,
  createBranchAt,
  errorBanner,
  graphCommits,
  mergeCommit,
  rebaseOnto,
  selectCommitView,
  selectedCommitId,
  checkoutDetached,
  unpushedCommitOids,
} from "../../stores/repoWorkspace";
import CommitGraphView from "./CommitGraphView.vue";
import type { GkMenuItem } from "../../types/contextMenu";
import GkContextMenu from "./GkContextMenu.vue";

const { t } = useI18n();

const ctxOpen = ref(false);
const ctxX = ref(0);
const ctxY = ref(0);
const ctxOid = ref<string | null>(null);

function onSelect(oid: string) {
  void selectCommitView(oid);
}

function onOpenContext(oid: string, ev: MouseEvent) {
  ctxOid.value = oid;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

const ctxItems = computed((): GkMenuItem[] => {
  if (!ctxOid.value) return [];
  return [
    { id: "view", label: t("ctx.commit.viewPatch") },
    { id: "copy", label: t("ctx.commit.copyOid") },
    { id: "branch", label: t("ctx.commit.createBranch") },
    { id: "detach", label: t("ctx.commit.checkoutDetached") },
    { id: "rebase", label: t("ctx.commit.rebaseOnto") },
    { id: "merge", label: t("ctx.commit.mergeIntoHead") },
    { id: "cherry", label: t("ctx.commit.cherryPick") },
  ];
});

async function onCtxSelect(id: string) {
  const oid = ctxOid.value;
  if (!oid) return;
  errorBanner.value = "";
  try {
    if (id === "view") {
      await selectCommitView(oid);
    } else if (id === "copy") {
      await navigator.clipboard.writeText(oid);
    } else if (id === "branch") {
      const name = window.prompt(t("ctx.branchNamePrompt"), "");
      if (name === null) return;
      const trimmed = name.trim();
      if (!trimmed) return;
      await createBranchAt(trimmed, oid, true);
    } else if (id === "detach") {
      await checkoutDetached(oid);
    } else if (id === "rebase") {
      if (!window.confirm(t("ctx.commit.confirmRebase"))) return;
      await rebaseOnto(oid);
    } else if (id === "merge") {
      await mergeCommit(oid);
    } else if (id === "cherry") {
      await cherryPickCommit(oid);
    }
  } catch (e) {
    errorBanner.value = String(e);
  }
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
        :unpushed-ids="unpushedCommitOids"
        @select="onSelect"
        @open-context="onOpenContext"
      />
    </div>
    <GkContextMenu
      :open="ctxOpen"
      :x="ctxX"
      :y="ctxY"
      :items="ctxItems"
      @close="ctxOpen = false"
      @select="onCtxSelect"
    />
  </section>
</template>
