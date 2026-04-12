<script setup lang="ts">
import {
  ArrowLeftRight,
  Circle,
  CircleMinus,
  CirclePlus,
  FileDiff,
} from "lucide-vue-next";
import { computed } from "vue";
import type { ChangeGroup } from "../../utils/changePathsToTree";

const props = withDefaults(
  defineProps<{
    label: string;
    group: ChangeGroup;
    /** Shown in aria-label alongside status letter */
    pathHint?: string;
  }>(),
  {},
);

type Kind = "add" | "delete" | "modify" | "rename" | "neutral";

const kind = computed((): Kind => {
  if (props.group === "untracked" || props.label === "??") return "add";
  if (props.label === "D") return "delete";
  if (props.label === "M") return "modify";
  if (props.label === "A") return "add";
  if (props.label === "R") return "rename";
  return "neutral";
});

const ariaLabel = computed(() => {
  const p = props.pathHint ? ` — ${props.pathHint}` : "";
  return `Status ${props.label}${p}`;
});
</script>

<template>
  <span
    class="inline-flex shrink-0 items-center justify-center"
    :title="label"
    role="img"
    :aria-label="ariaLabel"
  >
    <CirclePlus
      v-if="kind === 'add'"
      class="h-3.5 w-3.5 shrink-0 fill-emerald-500 stroke-emerald-800 dark:fill-emerald-400 dark:stroke-emerald-200"
      aria-hidden="true"
    />
    <CircleMinus
      v-else-if="kind === 'delete'"
      class="h-3.5 w-3.5 shrink-0 fill-red-500 stroke-red-900 dark:fill-red-500 dark:stroke-red-200"
      aria-hidden="true"
    />
    <FileDiff
      v-else-if="kind === 'modify'"
      class="h-3.5 w-3.5 shrink-0 fill-amber-500 stroke-amber-900 dark:fill-amber-400 dark:stroke-amber-200"
      aria-hidden="true"
    />
    <ArrowLeftRight
      v-else-if="kind === 'rename'"
      class="h-3.5 w-3.5 shrink-0 fill-sky-500 stroke-sky-900 dark:fill-sky-400 dark:stroke-sky-200"
      aria-hidden="true"
    />
    <Circle
      v-else
      class="h-2.5 w-2.5 shrink-0 fill-zinc-400 stroke-zinc-600 dark:fill-zinc-500 dark:stroke-zinc-300"
      aria-hidden="true"
    />
  </span>
</template>
