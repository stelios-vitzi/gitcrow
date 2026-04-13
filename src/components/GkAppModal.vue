<script setup lang="ts">
import { computed, onUnmounted, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  appModal,
  dismissPreferencesModal,
  resolveConfirmDialog,
} from "../stores/appModal";
import type { AppModalState } from "../stores/appModal";
import PreferencesForm from "./PreferencesForm.vue";

const { t } = useI18n();

/**
 * Read modal state through `computed` so the view always subscribes to `appModal` ref updates.
 * Imported refs used as `appModal.kind` in templates can fail to re-render when the ref is
 * replaced (Vue may not track nested keys on store refs consistently in production).
 */
const modal = computed(() => appModal.value);

const confirmModal = computed(
  (): Extract<AppModalState, { kind: "confirm" }> | null =>
    appModal.value.kind === "confirm" ? appModal.value : null,
);

function onBackdrop() {
  const k = appModal.value.kind;
  if (k === "confirm") resolveConfirmDialog(false);
  else if (k === "preferences") dismissPreferencesModal();
}

function onEsc(ev: KeyboardEvent) {
  if (ev.key !== "Escape") return;
  const k = appModal.value.kind;
  if (k === "closed") return;
  ev.preventDefault();
  if (k === "confirm") resolveConfirmDialog(false);
  else if (k === "preferences") dismissPreferencesModal();
}

watch(
  () => appModal.value.kind,
  (kind) => {
    window.removeEventListener("keydown", onEsc);
    if (kind !== "closed") window.addEventListener("keydown", onEsc);
  },
);

onUnmounted(() => window.removeEventListener("keydown", onEsc));
</script>

<template>
  <Teleport to="body">
    <div
      v-if="modal.kind !== 'closed'"
      class="fixed inset-0 z-[600] flex items-center justify-center bg-black/50 p-4"
      role="presentation"
      @mousedown.self="onBackdrop"
    >
      <div
        v-if="confirmModal"
        class="w-full max-w-md rounded-xl border border-zinc-200 bg-white p-6 shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
        role="dialog"
        :aria-label="confirmModal.title || t('dialog.confirmAria')"
        aria-modal="true"
      >
        <h2
          v-if="confirmModal.title"
          class="text-base font-semibold text-zinc-900 dark:text-neutral-100"
        >
          {{ confirmModal.title }}
        </h2>
        <p
          class="text-sm leading-relaxed text-zinc-700 dark:text-neutral-300"
          :class="confirmModal.title ? 'mt-3' : ''"
        >
          {{ confirmModal.message }}
        </p>
        <div class="mt-6 flex justify-end gap-2">
          <button
            type="button"
            class="rounded-lg border border-zinc-200 bg-white px-3 py-1.5 text-sm font-medium text-zinc-800 transition hover:bg-zinc-50 dark:border-white/15 dark:bg-transparent dark:text-neutral-200 dark:hover:bg-white/10"
            @click="resolveConfirmDialog(false)"
          >
            {{ t("common.cancel") }}
          </button>
          <button
            type="button"
            class="rounded-lg px-3 py-1.5 text-sm font-medium text-white transition"
            :class="
              confirmModal.danger
                ? 'bg-red-600 hover:bg-red-500 dark:bg-red-600 dark:hover:bg-red-500'
                : 'bg-emerald-600 hover:bg-emerald-500 dark:bg-emerald-600 dark:hover:bg-emerald-500'
            "
            @click="resolveConfirmDialog(true)"
          >
            {{ t("common.confirm") }}
          </button>
        </div>
      </div>

      <div
        v-else-if="modal.kind === 'preferences'"
        class="max-h-[min(90vh,760px)] w-full max-w-lg overflow-y-auto rounded-xl border border-zinc-200 bg-white p-6 shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
        role="dialog"
        aria-modal="true"
        :aria-label="t('prefs.title')"
        @mousedown.stop
      >
        <PreferencesForm />
      </div>
    </div>
  </Teleport>
</template>
