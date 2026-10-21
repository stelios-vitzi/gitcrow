<script setup lang="ts">
import { Channel, invoke } from '@tauri-apps/api/core'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import '@xterm/xterm/css/xterm.css'
import { appError } from '../utils/api'
const props = defineProps<{ repo: string }>()
const emit = defineEmits<{ error: [message: string] }>()
const host = ref<HTMLElement>()
let terminal: Terminal | undefined
let fit: FitAddon | undefined
let id = ''
let disposed = false
let observer: ResizeObserver | undefined
let paletteObserver: MutationObserver | undefined
defineExpose({
  selection: () => terminal?.getSelection() ?? '',
  paste: (text: string) => {
    terminal?.paste(text)
  },
  selectAll: () => {
    terminal?.selectAll()
  },
  clear: () => {
    terminal?.clear()
  },
})
function terminalTheme() {
  const style = getComputedStyle(document.documentElement)
  const color = (name: string) => style.getPropertyValue(`--${name}`).trim()
  return {
    background: color('bg'),
    foreground: color('text'),
    cursor: color('teal'),
    selectionBackground: color('selection'),
    black: color('sidebar-bg'),
    red: color('red'),
    green: color('green'),
    yellow: color('amber'),
    blue: color('blue'),
    magenta: color('violet'),
    cyan: color('teal'),
    white: color('text'),
    brightBlack: color('faint'),
  }
}
onMounted(async () => {
  terminal = new Terminal({
    cursorBlink: true,
    fontFamily: '"IBM Plex Mono", monospace',
    fontSize:
      Number.parseFloat(
        getComputedStyle(document.documentElement).getPropertyValue('--code-font-size'),
      ) || 11,
    scrollback: 3000,
    allowProposedApi: false,
    theme: terminalTheme(),
  })
  paletteObserver = new MutationObserver(() => {
    if (terminal) terminal.options.theme = terminalTheme()
  })
  paletteObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-palette'],
  })
  fit = new FitAddon()
  terminal.loadAddon(fit)
  terminal.open(host.value!)
  fit.fit()
  const channel = new Channel<number[]>()
  const earlyBytes: number[][] = []
  const write = (bytes: number[]) =>
    terminal?.write(new Uint8Array(bytes), () => {
      if (id) void invoke('terminal_ack', { id, bytes: bytes.length })
    })
  channel.onmessage = (bytes) => {
    if (!id) earlyBytes.push(bytes)
    else write(bytes)
  }
  try {
    id = await invoke<string>('terminal_start', { repo: props.repo, output: channel })
    for (const bytes of earlyBytes) write(bytes)
    if (disposed) {
      await invoke('terminal_close', { id })
      return
    }
    terminal.onData((data) => {
      void invoke('terminal_write', { id, data }).catch((e) => emit('error', appError(e).message))
    })
    const resize = () => {
      fit?.fit()
      if (terminal && id)
        void invoke('terminal_resize', { id, rows: terminal.rows, cols: terminal.cols })
    }
    observer = new ResizeObserver(resize)
    observer.observe(host.value!)
    resize()
    terminal.focus()
  } catch (e) {
    emit('error', appError(e).message)
  }
})
onBeforeUnmount(() => {
  disposed = true
  observer?.disconnect()
  paletteObserver?.disconnect()
  if (id) void invoke('terminal_close', { id })
  terminal?.dispose()
})
</script>
<template><div ref="host" class="terminal-host" aria-label="Repository terminal" /></template>
