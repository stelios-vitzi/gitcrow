<script setup lang="ts">
import { Cloud, GitBranch } from "lucide-vue-next";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { branches, checkoutLocalBranch, errorBanner } from "../../stores/repoWorkspace";

const { t } = useI18n();

const busyCheckout = ref(false);

const localBranches = computed(() => branches.value.filter((b) => !b.is_remote));
const remoteBranches = computed(() => branches.value.filter((b) => b.is_remote));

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
</script>

<template>
  <aside
    class="flex h-full min-h-0 w-[260px] shrink-0 flex-col border-r border-zinc-200 bg-zinc-100 dark:border-white/10 dark:bg-[#1e2229]"
  >
    <div
      class="shrink-0 border-b border-zinc-200 px-3 py-2 dark:border-white/10"
    >
      <p class="text-[10px] font-semibold uppercase tracking-wide text-neutral-500 dark:text-neutral-400">
        {{ t("gk.branchTab") }}
      </p>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-2 py-3">
      <p class="mb-1.5 px-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500">
        {{ t("gk.localBranches") }}
      </p>
      <ul class="space-y-0.5">
        <li v-for="b in localBranches" :key="'l-' + b.name">
          <button
            type="button"
            class="flex w-full items-center gap-1.5 rounded-md px-1.5 py-1 text-left text-[11px] transition-colors"
            :disabled="busyCheckout || b.is_head"
            :class="
              b.is_head
                ? 'bg-emerald-500/15 font-medium text-emerald-800 dark:text-emerald-200'
                : 'text-zinc-800 hover:bg-zinc-200/80 dark:text-neutral-200 dark:hover:bg-white/5'
            "
            @click="onBranchClick(b.name, b.is_remote)"
          >
            <GitBranch
              class="h-3.5 w-3.5 shrink-0 opacity-90"
              :class="b.is_head ? 'text-emerald-600 dark:text-emerald-400' : 'text-violet-500/90 dark:text-violet-400/90'"
              aria-hidden="true"
            />
            <span class="min-w-0 flex-1 truncate">{{ b.name }}</span>
            <span v-if="b.is_head" class="shrink-0 text-[9px] text-emerald-600 dark:text-emerald-400">{{
              t("gk.currentBranch")
            }}</span>
          </button>
        </li>
        <li v-if="!localBranches.length" class="px-2 py-4 text-[11px] text-neutral-500">
          {{ t("gk.noBranches") }}
        </li>
      </ul>

      <p class="mb-1.5 mt-4 px-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500">
        {{ t("gk.remoteBranches") }}
      </p>
      <ul class="space-y-0.5">
        <li v-for="b in remoteBranches" :key="'r-' + b.name">
          <button
            type="button"
            class="flex w-full items-center gap-1.5 truncate rounded-md px-1.5 py-1 text-left text-[11px] text-neutral-500 hover:bg-white/5"
            :title="t('gk.remoteCheckoutHint')"
            @click="onBranchClick(b.name, true)"
          >
            <Cloud class="h-3.5 w-3.5 shrink-0 text-sky-500/70 dark:text-sky-400/70" aria-hidden="true" />
            <span class="min-w-0 truncate">{{ b.name }}</span>
          </button>
        </li>
        <li v-if="!remoteBranches.length" class="px-2 py-2 text-[11px] text-neutral-600">
          {{ t("gk.noRemoteBranches") }}
        </li>
      </ul>
    </div>
  </aside>
</template>
