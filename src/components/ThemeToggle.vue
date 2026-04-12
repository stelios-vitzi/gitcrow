<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { useTheme } from "../composables/useTheme";

const { t } = useI18n();
const { preference, cycleTheme } = useTheme();
</script>

<template>
  <button
    type="button"
    class="no-drag rounded-md px-3 py-1.5 text-sm font-medium text-zinc-700 transition hover:bg-zinc-200 dark:text-neutral-100 dark:hover:bg-neutral-700"
    :title="t('theme.toggle')"
    @click="cycleTheme"
  >
    {{ t(`theme.${preference}`) }}
  </button>
</template>
