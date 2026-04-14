<script setup lang="ts">
import {
  File,
} from "lucide-vue-next";
import { computed, ref, watch } from "vue";
import { resolveVsCodeFileIconUrl } from "../../utils/vscodeFileIcons";

const props = defineProps<{
  path: string;
  compact?: boolean;
}>();

const iconUrl = computed(() => resolveVsCodeFileIconUrl(props.path));
const failed = ref(false);

watch(
  () => props.path,
  () => {
    failed.value = false;
  },
);
</script>

<template>
  <span class="inline-flex items-center gap-1 shrink-0">
    <img
      v-if="iconUrl && !failed"
      :src="iconUrl"
      alt=""
      class="h-3.5 w-3.5 shrink-0 object-contain"
      loading="lazy"
      decoding="async"
      @error="failed = true"
    />
    <File v-else class="h-3.5 w-3.5 shrink-0 text-sky-500/90 dark:text-sky-400/90" aria-hidden="true" />
  </span>
</template>
