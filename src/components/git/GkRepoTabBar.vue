<script setup lang="ts">
import { Plus, X } from "lucide-vue-next";
import { computed } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { useI18n } from "vue-i18n";
import {
  activeTabId,
  closeTab,
  errorBanner,
  normalizeRepoPath,
  openRepository,
  switchToTab,
  tabHasLocalChanges,
  tabs,
} from "../../stores/repoWorkspace";

const { t } = useI18n();

function labelForPath(path: string) {
  const parts = path.split(/[/\\]/).filter(Boolean);
  return parts[parts.length - 1] || path;
}

const orderedTabs = computed(() => tabs.value);

async function pickOpenNewTab() {
  const r = await open({ directory: true, multiple: false });
  if (r === null) return;
  const path = Array.isArray(r) ? r[0] : r;
  errorBanner.value = "";
  try {
    await openRepository(normalizeRepoPath(path));
  } catch (e) {
    errorBanner.value = t("git.errorOpen") + ": " + String(e);
  }
}
</script>

<template>
  <div
    class="app-no-drag flex h-9 shrink-0 items-center gap-1 border-b border-zinc-200 bg-zinc-50/90 px-1 dark:border-white/10 dark:bg-[#1a1d24]"
    role="tablist"
    :aria-label="t('gk.tabBarAria')"
  >
    <div class="flex min-w-0 flex-1 items-stretch gap-0.5 overflow-x-auto py-0.5">
      <div
        v-for="tab in orderedTabs"
        :key="tab.id"
        role="presentation"
        class="flex max-w-[220px] shrink-0 items-center rounded-md border text-[12px] transition-colors"
        :class="
          activeTabId === tab.id
            ? 'border-emerald-500/50 bg-white shadow-sm dark:border-emerald-500/40 dark:bg-[#252a33]'
            : 'border-transparent bg-transparent hover:bg-white/60 dark:hover:bg-white/5'
        "
      >
        <button
          type="button"
          role="tab"
          class="min-w-0 flex-1 truncate px-2 py-1 text-left"
          :class="
            activeTabId === tab.id
              ? 'text-zinc-900 dark:text-neutral-100'
              : 'text-neutral-600 dark:text-neutral-400'
          "
          :title="tab.path"
          :aria-selected="activeTabId === tab.id"
          @click="switchToTab(tab.id)"
        >
          <span class="inline-flex items-center gap-1.5">
            <span>{{ labelForPath(tab.path) }}</span>
            <span
              v-if="tabHasLocalChanges(tab.path)"
              class="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-400/80 dark:bg-neutral-500/70"
              aria-hidden="true"
            />
          </span>
        </button>
        <button
          type="button"
          class="flex h-7 w-7 shrink-0 items-center justify-center rounded-r-md text-neutral-500 transition-colors hover:bg-black/5 hover:text-zinc-800 dark:hover:bg-white/10 dark:hover:text-neutral-200"
          :title="t('gk.closeTab')"
          @click="closeTab(tab.id)"
        >
          <X class="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>
    </div>
    <button
      type="button"
      class="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-dashed border-zinc-300 text-zinc-500 transition-colors hover:border-emerald-500/50 hover:bg-white hover:text-emerald-700 dark:border-white/15 dark:hover:border-emerald-500/40 dark:hover:bg-white/5 dark:hover:text-emerald-300"
      :title="t('gk.newProjectTab')"
      @click="pickOpenNewTab"
    >
      <Plus class="h-4 w-4" aria-hidden="true" />
    </button>
  </div>
</template>
