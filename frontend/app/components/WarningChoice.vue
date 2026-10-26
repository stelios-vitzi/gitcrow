<script setup lang="ts">
defineProps<{ warningKey: string }>()
defineEmits<{ hide: [key: string] }>()
</script>
<template>
  <label class="warning-choice">
    <input type="checkbox" @change="$emit('hide', warningKey)" />
    <span>Don't show again</span>
  </label>
</template>
