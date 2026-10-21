<script setup lang="ts">
import type { ContextAction } from '../utils/contextMenu'
const props = defineProps<{
  x: number
  y: number
  title: string
  actions: ContextAction[]
  origin: HTMLElement
}>()
const emit = defineEmits<{ close: []; choose: [action: ContextAction] }>()
const menu = ref<HTMLElement>()
const position = ref({ left: `${props.x}px`, top: `${props.y}px` })
function buttons() {
  return [...(menu.value?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])]
}
function dismiss(restore = false) {
  emit('close')
  if (restore && props.origin.isConnected) props.origin.focus({ preventScroll: true })
}
function outside(event: Event) {
  if (event.target instanceof Node && !menu.value?.contains(event.target)) dismiss()
}
function keydown(event: KeyboardEvent) {
  const items = buttons()
  const index = items.indexOf(document.activeElement as HTMLButtonElement)
  if (event.key === 'Escape' || event.key === 'Tab') {
    event.preventDefault()
    event.stopPropagation()
    dismiss(true)
  } else if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
    event.preventDefault()
    const next =
      event.key === 'Home'
        ? 0
        : event.key === 'End'
          ? items.length - 1
          : (index + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length
    items[next]?.focus()
  } else if (event.key.length === 1 && !event.ctrlKey && !event.metaKey) {
    const next = [...items.slice(index + 1), ...items.slice(0, index + 1)].find((item) =>
      item.textContent?.trim().toLowerCase().startsWith(event.key.toLowerCase()),
    )
    next?.focus()
  }
}
onMounted(async () => {
  menu.value?.showPopover()
  await nextTick()
  const bounds = menu.value!.getBoundingClientRect()
  position.value = {
    left: `${Math.max(8, Math.min(props.x, innerWidth - bounds.width - 8))}px`,
    top: `${Math.max(8, Math.min(props.y, innerHeight - bounds.height - 8))}px`,
  }
  buttons()[0]?.focus({ preventScroll: true })
  document.addEventListener('pointerdown', outside, true)
  document.addEventListener('scroll', outside, true)
  window.addEventListener('resize', dismissOnResize)
})
function dismissOnResize() {
  dismiss()
}
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', outside, true)
  document.removeEventListener('scroll', outside, true)
  window.removeEventListener('resize', dismissOnResize)
})
</script>
<template>
  <Teleport :to="origin.closest('dialog') ?? 'body'">
    <div
      ref="menu"
      popover="manual"
      class="context-menu"
      role="menu"
      :aria-label="title"
      :style="position"
      @keydown.stop="keydown"
      @contextmenu.stop.prevent
    >
      <div class="context-menu-title" aria-hidden="true">{{ title }}</div>
      <template v-for="(action, index) in actions" :key="index">
        <div v-if="action.separator" role="separator" class="context-menu-divider" />
        <button role="menuitem" :disabled="action.disabled" @click="emit('choose', action)">
          {{ action.label }}
        </button>
      </template>
    </div>
  </Teleport>
</template>
