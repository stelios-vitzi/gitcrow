<script setup lang="ts">
import { computed, onMounted, onUnmounted } from "vue";
import type { GkMenuItem } from "../../types/contextMenu";

const props = defineProps<{
  open: boolean;
  x: number;
  y: number;
  items: GkMenuItem[];
}>();

const emit = defineEmits<{
  close: [];
  select: [id: string];
}>();

function clamp(n: number, min: number, max: number) {
  return Math.min(Math.max(n, min), max);
}

const panelStyle = computed(() => {
  const w = 268;
  const approxH = props.items.length * 34 + 12;
  const x = clamp(props.x, 8, Math.max(8, window.innerWidth - w - 8));
  const y = clamp(props.y, 8, Math.max(8, window.innerHeight - Math.min(approxH, window.innerHeight * 0.7) - 8));
  return { left: `${x}px`, top: `${y}px`, width: `${w}px` };
});

function onPick(id: string) {
  const it = props.items.find((i) => i.id === id);
  if (it?.disabled) return;
  emit("select", id);
  emit("close");
}

function onKey(ev: KeyboardEvent) {
  if (ev.key === "Escape") emit("close");
}

onMounted(() => {
  document.addEventListener("keydown", onKey);
});
onUnmounted(() => {
  document.removeEventListener("keydown", onKey);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="fixed inset-0 z-[500]"
      @mousedown.self="emit('close')"
    >
      <ul
        class="absolute z-[501] max-h-[min(70vh,440px)] overflow-y-auto rounded-md border border-zinc-200 bg-white py-1 text-[12px] shadow-lg dark:border-white/15 dark:bg-[#1e2229]"
        :style="panelStyle"
        role="menu"
        @mousedown.stop
      >
        <li v-for="item in items" :key="item.id" role="none">
          <button
            type="button"
            role="menuitem"
            class="flex w-full px-3 py-1.5 text-left transition-colors"
            :class="
              item.disabled
                ? 'cursor-not-allowed opacity-40'
                : item.danger
                  ? 'text-red-600 hover:bg-red-500/10 dark:text-red-400'
                  : 'text-zinc-900 hover:bg-zinc-100 dark:text-neutral-100 dark:hover:bg-white/10'
            "
            :disabled="item.disabled"
            @click="onPick(item.id)"
          >
            {{ item.label }}
          </button>
        </li>
      </ul>
    </div>
  </Teleport>
</template>
