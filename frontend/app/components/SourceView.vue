<script setup lang="ts">
import { languageForPath } from '../utils/language'
const props = defineProps<{ text: string; path: string; binary: boolean }>()
const html = ref('')
let worker: Worker | undefined
let sequence = 0
function highlight() {
  html.value = ''
  worker?.postMessage({
    id: ++sequence,
    text: props.text,
    lang: languageForPath(props.path),
  })
}
onMounted(() => {
  worker = new Worker(new URL('../workers/highlight.ts', import.meta.url), { type: 'module' })
  worker.onmessage = (e) => {
    if (e.data.id === sequence) html.value = e.data.html
  }
  highlight()
})
watch(() => [props.text, props.path], highlight)
onBeforeUnmount(() => worker?.terminate())
</script>
<template>
  <div v-if="binary" class="viewer-empty">
    Binary or unsupported encoding. Open this file in an external editor.
  </div>
  <div v-else class="source-view">
    <div v-if="html" class="highlighted" v-html="html" />
    <pre v-else>{{ text }}</pre>
  </div>
</template>
