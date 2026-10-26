<script setup lang="ts">
import { X } from '@lucide/vue'
defineProps<{ title: string }>()
const titleId = useId()
const emit = defineEmits<{ close: [] }>()
const dialog = ref<HTMLDialogElement>()
onMounted(() => dialog.value?.showModal())
</script>
<template>
  <dialog
    ref="dialog"
    class="modal"
    :aria-labelledby="titleId"
    @cancel.prevent="emit('close')"
    @click="
      (e) => {
        if (e.target === dialog) emit('close')
      }
    "
  >
    <header>
      <h2 :id="titleId">{{ title }}</h2>
      <button class="icon-button" aria-label="Close dialog" @click="emit('close')">
        <X :size="18" />
      </button>
    </header>
    <slot />
  </dialog>
</template>
