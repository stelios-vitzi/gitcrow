<script setup lang="ts">
import { computed } from "vue";
import { highlightCodeToHtml, inferLanguageFromPath } from "../../utils/codeHighlight";

const props = withDefaults(
  defineProps<{
    text: string;
    language?: string | null;
    path?: string | null;
    startLine?: number;
  }>(),
  {
    language: null,
    path: null,
    startLine: 1,
  },
);

const normalizedLines = computed(() => (props.text ?? "").replace(/\r\n/g, "\n").split("\n"));
const resolvedLanguage = computed(() => props.language || inferLanguageFromPath(props.path));
const htmlLines = computed(() => normalizedLines.value.map((line) => highlightCodeToHtml(line, resolvedLanguage.value)));
</script>

<template>
  <div class="codeblock rounded-md border border-[#3c3c3c] bg-[#1e1e1e]">
    <div v-if="text" class="overflow-auto">
      <div
        v-for="(line, idx) in htmlLines"
        :key="`ln-${idx}`"
        class="grid min-w-full grid-cols-[56px_minmax(0,1fr)] font-mono text-[12px] leading-6 text-[#d4d4d4]"
      >
        <span class="select-none border-r border-[#3c3c3c] px-2 text-right text-[#858585]">
          {{ startLine + idx }}
        </span>
        <span class="hljs whitespace-pre px-3" v-html="line || '&nbsp;'" />
      </div>
    </div>
    <p v-else class="px-3 py-2 text-xs text-[#858585]">—</p>
  </div>
</template>

<style scoped></style>
