<script setup lang="ts">
import { User } from "lucide-vue-next";
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { commitIdentityPreview } from "../../stores/repoWorkspace";
import { openWindowPrefsModal } from "../../stores/windowPrefsModal";

const { t } = useI18n();

const sourceHint = computed(() => {
  const p = commitIdentityPreview.value;
  if (!p) return "";
  const host = p.matchedAccountHost;
  switch (p.source) {
    case "app":
      return t("gk.identitySourceApp");
    case "app_derived":
      return t("gk.identitySourceAppDerived");
    case "account":
      return host
        ? t("gk.identitySourceAccount", { host })
        : t("gk.identitySourceAccountGeneric");
    case "repo_config":
      return t("gk.identitySourceRepo");
    case "default":
      return t("gk.identitySourceDefault");
    default:
      return "";
  }
});

const originHint = computed(() => {
  const u = commitIdentityPreview.value?.originUrl;
  if (!u) return null;
  return t("gk.identityOriginHint", { url: u });
});

function openPrefs() {
  openWindowPrefsModal();
}
</script>

<template>
  <div
    v-if="commitIdentityPreview"
    role="region"
    :aria-label="t('gk.commitAuthorRegionAria')"
    class="flex items-start gap-2 rounded-md border px-2 py-1.5 text-left"
    :class="
      commitIdentityPreview.source === 'default'
        ? 'border-amber-400/50 bg-amber-500/10 dark:border-amber-500/30 dark:bg-amber-500/10'
        : 'border-zinc-200/90 bg-white/80 dark:border-white/10 dark:bg-[#141920]'
    "
  >
    <User class="mt-0.5 h-3.5 w-3.5 shrink-0 text-neutral-500" aria-hidden="true" />
    <div class="min-w-0 flex-1">
      <p class="truncate font-mono text-[11px] text-zinc-800 dark:text-neutral-200">
        {{ commitIdentityPreview.name }}
        <span class="text-neutral-500">&lt;{{ commitIdentityPreview.email }}&gt;</span>
      </p>
      <p class="mt-0.5 text-[10px] leading-snug text-neutral-500">
        {{ sourceHint }}
      </p>
      <p v-if="originHint" class="mt-0.5 truncate text-[10px] text-neutral-400" :title="commitIdentityPreview.originUrl ?? undefined">
        {{ originHint }}
      </p>
    </div>
    <button
      type="button"
      class="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium text-emerald-700 hover:bg-emerald-500/15 dark:text-emerald-400 dark:hover:bg-emerald-500/10"
      @click="openPrefs"
    >
      {{ t("gk.identityOpenSettings") }}
    </button>
  </div>
</template>
