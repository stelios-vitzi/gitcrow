<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  closeRepository,
  errorBanner,
  openRepository,
  recentRepos,
  refresh,
  summary,
} from "../../stores/repoWorkspace";

const { t } = useI18n();

const busy = ref(false);
const recentOpen = ref(false);

const repoLabel = computed(() => {
  const p = summary.value?.path;
  if (!p) return "";
  const parts = p.split(/[/\\]/).filter(Boolean);
  return parts[parts.length - 1] || p;
});

function stubRemote(kind: "fetch" | "pull" | "push") {
  void kind;
  errorBanner.value = t("gk.comingSoon");
}

async function onRefresh() {
  busy.value = true;
  try {
    await refresh();
  } finally {
    busy.value = false;
  }
}

async function pickRecent(path: string) {
  recentOpen.value = false;
  errorBanner.value = "";
  try {
    await openRepository(path);
  } catch (e) {
    errorBanner.value = t("git.errorOpen") + ": " + String(e);
  }
}

function onRecentToggle(e: Event) {
  recentOpen.value = (e.target as HTMLDetailsElement).open;
}
</script>

<template>
  <div
    class="app-no-drag flex h-11 shrink-0 items-center gap-3 border-b border-zinc-200 bg-zinc-100 px-3 dark:border-white/10 dark:bg-[#1e2229]"
    role="toolbar"
    :aria-label="t('gk.toolbarAria')"
  >
    <div class="min-w-0 flex-1">
      <p class="truncate text-sm font-semibold text-zinc-900 dark:text-neutral-100" :title="summary?.path">
        {{ repoLabel }}
      </p>
      <p class="truncate text-[11px] text-neutral-500">
        {{ t("shell.branch") }}
        <span
          class="ml-1 rounded-md bg-emerald-500/15 px-2 py-0.5 font-mono text-[11px] text-emerald-700 dark:text-emerald-300"
          >{{ summary?.branch }}</span
        >
      </p>
    </div>

    <div class="hidden items-center gap-1 sm:flex">
      <button type="button" class="gk-toolbar-btn" @click="stubRemote('fetch')">
        {{ t("gk.fetch") }}
      </button>
      <button type="button" class="gk-toolbar-btn" @click="stubRemote('pull')">
        {{ t("gk.pull") }}
      </button>
      <button type="button" class="gk-toolbar-btn" @click="stubRemote('push')">
        {{ t("gk.push") }}
      </button>
    </div>

    <div class="relative flex shrink-0 items-center gap-1">
      <details class="relative" :open="recentOpen" @toggle="onRecentToggle">
        <summary
          class="gk-toolbar-btn list-none cursor-pointer select-none [&::-webkit-details-marker]:hidden"
        >
          {{ t("gk.openRecent") }}
        </summary>
        <ul
          class="absolute right-0 z-20 mt-1 max-h-56 min-w-[240px] overflow-y-auto rounded-md border border-zinc-200 bg-white py-1 text-sm shadow-lg dark:border-white/10 dark:bg-[#252a33]"
        >
          <li v-if="!recentRepos.length" class="px-3 py-2 text-neutral-500">{{ t("git.noRecent") }}</li>
          <li v-for="p in recentRepos" :key="p">
            <button
              type="button"
              class="block w-full truncate px-3 py-2 text-left text-neutral-700 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/5"
              @click="pickRecent(p)"
            >
              {{ p }}
            </button>
          </li>
        </ul>
      </details>

      <button
        type="button"
        class="icon-btn"
        :title="t('shell.refresh')"
        :disabled="busy"
        @click="onRefresh"
      >
        ↻
      </button>
      <button
        type="button"
        class="icon-btn text-red-500 hover:bg-red-500/10 dark:text-red-400"
        :title="t('shell.closeRepo')"
        @click="closeRepository"
      >
        ×
      </button>
    </div>
  </div>
</template>
