<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { LeftNavTab } from "../../stores/shellUi";
import { leftNavTab } from "../../stores/shellUi";
import {
  branches,
  checkoutLocalBranch,
  errorBanner,
  selectFileForPreview,
  tree,
} from "../../stores/repoWorkspace";
import FileTree from "./FileTree.vue";
import GkChangesPanel from "./GkChangesPanel.vue";

const { t } = useI18n();

const busyCheckout = ref(false);

const localBranches = computed(() => branches.value.filter((b) => !b.is_remote));
const remoteBranches = computed(() => branches.value.filter((b) => b.is_remote));

function setNav(tab: LeftNavTab) {
  leftNavTab.value = tab;
}

async function onBranchClick(name: string, isRemote: boolean) {
  if (isRemote) {
    errorBanner.value = t("gk.remoteCheckoutHint");
    return;
  }
  busyCheckout.value = true;
  errorBanner.value = "";
  try {
    await checkoutLocalBranch(name);
  } catch (e) {
    errorBanner.value = String(e);
  } finally {
    busyCheckout.value = false;
  }
}

function onTreePick(path: string) {
  void selectFileForPreview(path);
}
</script>

<template>
  <aside
    class="flex h-full min-h-0 w-[260px] shrink-0 flex-col border-r border-zinc-200 bg-zinc-100 dark:border-white/10 dark:bg-[#1e2229]"
  >
    <div class="grid shrink-0 grid-cols-3 gap-0.5 border-b border-zinc-200 p-1 dark:border-white/10">
      <button
        type="button"
        class="min-w-0 rounded-md px-1.5 py-1.5 text-[11px] font-medium transition-colors sm:text-[12px]"
        :class="
          leftNavTab === 'branches'
            ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/10 dark:text-white'
            : 'text-neutral-500 hover:bg-white/50 dark:hover:bg-white/5'
        "
        @click="setNav('branches')"
      >
        {{ t("gk.branchTab") }}
      </button>
      <button
        type="button"
        class="min-w-0 rounded-md px-1.5 py-1.5 text-[11px] font-medium transition-colors sm:text-[12px]"
        :class="
          leftNavTab === 'files'
            ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/10 dark:text-white'
            : 'text-neutral-500 hover:bg-white/50 dark:hover:bg-white/5'
        "
        @click="setNav('files')"
      >
        {{ t("gk.filesTab") }}
      </button>
      <button
        type="button"
        class="min-w-0 rounded-md px-1.5 py-1.5 text-[11px] font-medium transition-colors sm:text-[12px]"
        :class="
          leftNavTab === 'changes'
            ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/10 dark:text-white'
            : 'text-neutral-500 hover:bg-white/50 dark:hover:bg-white/5'
        "
        @click="setNav('changes')"
      >
        {{ t("gk.changesTab") }}
      </button>
    </div>

    <div v-if="leftNavTab === 'branches'" class="min-h-0 flex-1 overflow-y-auto px-2 py-3">
      <p class="mb-1.5 px-1 text-[10px] font-semibold uppercase tracking-wider text-neutral-500">
        {{ t("gk.localBranches") }}
      </p>
      <ul class="space-y-0.5">
        <li v-for="b in localBranches" :key="'l-' + b.name">
          <button
            type="button"
            class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-[13px] transition-colors"
            :disabled="busyCheckout || b.is_head"
            :class="
              b.is_head
                ? 'bg-emerald-500/15 font-medium text-emerald-800 dark:text-emerald-200'
                : 'text-zinc-800 hover:bg-zinc-200/80 dark:text-neutral-200 dark:hover:bg-white/5'
            "
            @click="onBranchClick(b.name, b.is_remote)"
          >
            <span class="min-w-0 flex-1 truncate">{{ b.name }}</span>
            <span v-if="b.is_head" class="shrink-0 text-[10px] text-emerald-600 dark:text-emerald-400">{{
              t("gk.currentBranch")
            }}</span>
          </button>
        </li>
        <li v-if="!localBranches.length" class="px-2 py-4 text-xs text-neutral-500">
          {{ t("gk.noBranches") }}
        </li>
      </ul>

      <p class="mb-1.5 mt-5 px-1 text-[10px] font-semibold uppercase tracking-wider text-neutral-500">
        {{ t("gk.remoteBranches") }}
      </p>
      <ul class="space-y-0.5">
        <li v-for="b in remoteBranches" :key="'r-' + b.name">
          <button
            type="button"
            class="w-full truncate rounded-md px-2 py-1.5 text-left text-[12px] text-neutral-500 hover:bg-white/5"
            :title="t('gk.remoteCheckoutHint')"
            @click="onBranchClick(b.name, true)"
          >
            {{ b.name }}
          </button>
        </li>
        <li v-if="!remoteBranches.length" class="px-2 py-2 text-xs text-neutral-600">
          {{ t("gk.noRemoteBranches") }}
        </li>
      </ul>
    </div>

    <div v-else-if="leftNavTab === 'files'" class="min-h-0 flex-1 overflow-y-auto px-2 py-3">
      <p class="mb-2 px-1 text-[10px] font-semibold uppercase tracking-wider text-neutral-500">
        {{ t("git.explorerTitle") }}
      </p>
      <FileTree :nodes="tree" @pick="onTreePick" />
    </div>

    <GkChangesPanel v-else />
  </aside>
</template>
