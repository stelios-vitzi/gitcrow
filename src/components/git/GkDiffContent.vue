<script setup lang="ts">
import { computed } from "vue";
import { parseUnifiedDiffForDisplay } from "../../utils/parseUnifiedDiff";

const props = defineProps<{
  text: string;
}>();

const lines = computed(() => parseUnifiedDiffForDisplay(props.text ?? ""));
</script>

<template>
  <div class="font-mono text-[12px] leading-snug">
    <div
      v-for="(line, i) in lines"
      :key="i"
      class="border-l-2 py-0.5 pl-2 pr-1 break-all whitespace-pre-wrap"
      :class="{
        'border-transparent text-zinc-700 dark:text-neutral-400': line.kind === 'context',
        'border-red-500/90 bg-red-500/10 text-red-900 dark:border-red-400 dark:bg-red-950/50 dark:text-red-100':
          line.kind === 'remove',
        'border-emerald-600/90 bg-emerald-500/10 text-emerald-900 dark:border-emerald-400 dark:bg-emerald-950/40 dark:text-emerald-100':
          line.kind === 'add',
      }"
    >
      {{ line.text }}
    </div>
    <p v-if="!lines.length" class="text-xs text-zinc-500 dark:text-neutral-500">—</p>
  </div>
</template>
