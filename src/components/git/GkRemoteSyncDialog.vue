<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  closeRemoteDialog,
  remoteDialogOpen,
  remoteGitRunning,
  remoteLog,
  remoteOpKind,
  remotePercent,
  remotePhase,
} from "../../stores/remoteSync";

const { t } = useI18n();

function onBackdropPointerDown() {
  if (remoteGitRunning.value) return;
  closeRemoteDialog();
}

const opLabel = computed(() => {
  const k = remoteOpKind.value;
  if (k === "fetch") return t("gk.fetch");
  if (k === "pull") return t("gk.pull");
  if (k === "push") return t("gk.push");
  return "";
});

const percentLabel = computed(() => {
  if (remotePercent.value != null) return `${remotePercent.value}%`;
  if (remotePhase.value === "running") return t("gk.remoteSyncIndeterminate");
  return "—";
});

const barPercent = computed(() => {
  if (remotePercent.value == null) return null;
  return Math.min(100, Math.max(0, remotePercent.value));
});

const showIndeterminate = computed(
  () => remotePhase.value === "running" && remotePercent.value === null,
);
</script>

<template>
  <Teleport to="body">
    <div
      v-if="remoteDialogOpen"
      class="fixed inset-0 z-[200] flex items-center justify-center bg-black/50 p-4"
      role="presentation"
      @mousedown.self="onBackdropPointerDown"
    >
      <div
        class="flex max-h-[min(90vh,560px)] w-full max-w-lg flex-col overflow-hidden rounded-xl border border-zinc-200 bg-white shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
        role="dialog"
        :aria-label="t('gk.remoteSyncDialogAria')"
        aria-modal="true"
      >
        <div class="border-b border-zinc-200 px-4 py-3 dark:border-white/10">
          <h2 class="text-base font-semibold text-zinc-900 dark:text-neutral-100">
            {{ t("gk.remoteSyncTitle", { op: opLabel }) }}
          </h2>
          <p class="mt-1 text-xs text-zinc-500 dark:text-neutral-400">
            {{ t("gk.remoteSyncProgressLabel") }}:
            <span class="font-mono text-zinc-800 dark:text-neutral-200">{{ percentLabel }}</span>
          </p>
        </div>

        <div class="shrink-0 px-4 pt-3">
          <div
            v-if="showIndeterminate"
            class="relative h-2.5 w-full overflow-hidden rounded-full bg-zinc-200 dark:bg-white/10"
            :title="t('gk.remoteSyncIndeterminate')"
          >
            <div class="remote-sync-indeterminate absolute inset-y-0 w-1/3 rounded-full bg-emerald-500" />
          </div>
          <div
            v-else
            class="h-2.5 w-full overflow-hidden rounded-full bg-zinc-200 dark:bg-white/10"
            role="progressbar"
            :aria-valuenow="barPercent ?? undefined"
            aria-valuemin="0"
            aria-valuemax="100"
          >
            <div
              class="h-full rounded-full bg-emerald-500 transition-[width] duration-150 ease-out"
              :style="{ width: `${barPercent ?? 0}%` }"
            />
          </div>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
          <p class="mb-1 text-[11px] font-medium uppercase tracking-wide text-zinc-500 dark:text-neutral-500">
            {{ t("gk.remoteSyncOutputLabel") }}
          </p>
          <pre
            class="max-h-48 overflow-auto whitespace-pre-wrap break-words rounded-md border border-zinc-200 bg-zinc-50 p-2 font-mono text-[11px] leading-relaxed text-zinc-800 dark:border-white/10 dark:bg-black/30 dark:text-neutral-200"
          >{{ remoteLog || t("gk.remoteSyncNoOutput") }}</pre>

          <p
            v-if="remotePhase === 'success'"
            class="mt-3 text-sm font-medium text-emerald-700 dark:text-emerald-400"
          >
            {{ t("gk.remoteSyncOk") }}
          </p>
          <p
            v-else-if="remotePhase === 'error'"
            class="mt-3 text-sm font-medium text-red-600 dark:text-red-400"
          >
            {{ t("gk.remoteSyncErr") }}
          </p>
        </div>

        <div class="flex justify-end gap-2 border-t border-zinc-200 px-4 py-3 dark:border-white/10">
          <button
            type="button"
            class="btn-primary text-sm"
            :disabled="remoteGitRunning"
            @click="closeRemoteDialog"
          >
            {{ t("gk.remoteSyncClose") }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.remote-sync-indeterminate {
  animation: remote-sync-slide 1.15s linear infinite;
}

@keyframes remote-sync-slide {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(400%);
  }
}
</style>
