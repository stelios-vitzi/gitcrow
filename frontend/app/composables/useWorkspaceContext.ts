import type { Commit } from '../types/bindings'
import type { ContextAction } from '../utils/contextMenu'
import { desktop } from '../utils/api'
interface Handlers {
  branch: (action: string, name?: string, target?: string) => unknown
  checkout: (commit: Commit) => unknown
  remote: (action: string) => unknown
  stage: (paths: string[], unstage?: boolean) => unknown
  external: (editor: boolean, path?: string) => unknown
  open: () => unknown
  clone: () => unknown
  settings: () => unknown
  closeDialog: () => unknown
  toggleLayout: () => unknown
  toggleTerminal: () => unknown
  terminalVisible: Ref<boolean>
  terminal: Ref<
    | {
        selection: () => string
        paste: (text: string) => void
        selectAll: () => void
        clear: () => void
      }
    | undefined
  >
}
export function useWorkspaceContext(w: ReturnType<typeof useWorkspace>, handlers: Handlers) {
  const {
    repository,
    repos,
    activeId,
    refs,
    commits,
    selected,
    selectedPath,
    mode,
    staged,
    status,
    preferences,
    sourceMode,
    busy,
    loading,
  } = w
  const menu = shallowRef<{
    x: number
    y: number
    title: string
    actions: ContextAction[]
    origin: HTMLElement
    key: number
  }>()
  let key = 0
  const writable = () => !!repository.value?.trusted && !repository.value.bare && !busy.value
  async function choose(action: ContextAction) {
    if (action.disabled) return
    const origin = menu.value?.origin
    menu.value = undefined
    origin?.focus({ preventScroll: true })
    await w.guard(async () => {
      await action.run()
    })
  }
  function open(event: MouseEvent | KeyboardEvent) {
    const target = event.target instanceof Element ? event.target : null
    if (!target || target.closest('.context-menu')) return
    event.preventDefault()
    const origin = (target.closest<HTMLElement>('button, input, textarea, select, [tabindex]') ??
      (target instanceof HTMLElement ? target : target.closest<HTMLElement>('.app-shell')))!
    const bounds = origin.getBoundingClientRect()
    const pointer = event instanceof MouseEvent && (event.clientX || event.clientY)
    const x = pointer ? event.clientX : bounds.left + 12
    const y = pointer ? event.clientY : bounds.top + Math.min(bounds.height, 30)
    const actions: ContextAction[] = []
    let title = 'Workspace'
    const add = (label: string, run: () => unknown, disabled = false, separator = false) =>
      actions.push({ label, run, disabled, separator })
    const copy = (label: string, text: string) =>
      add(label, () => navigator.clipboard.writeText(text), !text)
    const editor = target.closest('input, textarea')
    const branchElement = target.closest<HTMLElement>('[data-branch]')
    const fileElement = target.closest<HTMLElement>('[data-file-path]')
    const repoElement = target.closest<HTMLElement>('[data-repo-id]')
    const commitElement = target.closest<HTMLElement>('[data-oid]')
    const selectedText = window.getSelection()?.toString() ?? ''
    if (target.closest('.terminal-host')) {
      title = 'Terminal'
      copy('Copy selection', handlers.terminal.value?.selection() ?? '')
      add(
        'Paste',
        async () => handlers.terminal.value?.paste(await navigator.clipboard.readText()),
        !writable(),
      )
      add('Select all', () => handlers.terminal.value?.selectAll())
      add('Clear terminal', () => handlers.terminal.value?.clear(), false, true)
      add('Hide terminal', handlers.toggleTerminal)
    } else if (editor instanceof HTMLInputElement || editor instanceof HTMLTextAreaElement) {
      title = 'Text editing'
      const start = editor.selectionStart,
        end = editor.selectionEnd
      const selection = start !== null && end !== null ? editor.value.slice(start, end) : ''
      const editable = !editor.disabled && !editor.readOnly && start !== null && end !== null
      const replace = (text: string) => {
        editor.focus()
        editor.setRangeText(text, start!, end!, 'end')
        editor.dispatchEvent(new Event('input', { bubbles: true }))
      }
      const secret = editor instanceof HTMLInputElement && editor.type === 'password'
      add(
        'Cut',
        async () => {
          await navigator.clipboard.writeText(selection)
          replace('')
        },
        !editable || !selection || secret,
      )
      add('Copy', () => navigator.clipboard.writeText(selection), !selection || secret)
      add('Paste', async () => replace(await navigator.clipboard.readText()), !editable)
      add(
        'Select all',
        () => {
          editor.focus()
          editor.select()
        },
        editor.disabled,
        true,
      )
    } else if (target.closest('.modal')) {
      title = target.closest('.modal')?.querySelector('h2')?.textContent ?? 'Dialog'
      if (selectedText) copy('Copy selection', selectedText)
      add('Close dialog', handlers.closeDialog)
    } else if (branchElement) {
      const ref = refs.value.find((r) => r.fullName === branchElement.dataset.branch)
      if (!ref) return
      title = ref.name
      if (ref.kind === 'local') {
        add(
          'Switch to branch…',
          () => handlers.branch('switch', ref.name),
          !writable() || ref.current,
        )
        add('Rename branch…', () => handlers.branch('rename', ref.name), !writable())
        add(
          'Delete merged branch…',
          () => handlers.branch('delete', ref.name),
          !writable() || ref.current,
        )
      } else if (ref.kind === 'remote')
        add('Track remote branch…', () => handlers.branch('track', ref.name), !writable())
      copy(ref.kind === 'tag' ? 'Copy tag name' : 'Copy branch name', ref.name)
      copy('Copy commit hash', ref.oid)
      add('Create branch…', () => handlers.branch('create'), !writable(), true)
    } else if (repoElement) {
      const repo = repos.value.find((r) => r.id === repoElement.dataset.repoId)
      if (!repo) return
      title = repo.name
      add(
        'Switch to repository',
        () => w.activate(repo.id),
        !!busy.value || repo.id === activeId.value,
      )
      copy('Copy repository path', repo.path)
      add('Close repository', () => w.close(repo.id), !!busy.value, true)
    } else if (fileElement || target.closest('.code-pane')) {
      const path = fileElement?.dataset.filePath ?? selectedPath.value
      const cached = fileElement ? fileElement.dataset.cached === 'true' : staged.value
      title = path || 'File viewer'
      add(
        'View diff',
        async () => {
          sourceMode.value = false
          await w.loadFile(path, cached)
        },
        !path,
      )
      add(
        'View source',
        async () => {
          sourceMode.value = true
          await w.loadFile(path, cached)
        },
        !path,
      )
      if (mode.value === 'changes') {
        const file = status.value.files.find((f) => f.path === path)
        add(
          cached ? 'Unstage file' : 'Stage file',
          () => handlers.stage(file?.oldPath ? [file.oldPath, path] : [path], cached),
          !writable() || !file,
        )
      }
      add('Open in external editor', () => handlers.external(true, path), !writable() || !path)
      copy('Copy file path', path)
      if (selectedText) copy('Copy selection', selectedText)
      add(
        preferences.value.diffLayout === 'split' ? 'Use unified diff' : 'Use side-by-side diff',
        handlers.toggleLayout,
        false,
        true,
      )
    } else if (commitElement || target.closest('.commit-meta')) {
      const commit = commitElement
        ? commits.value.find((c) => c.oid === commitElement.dataset.oid)
        : selected.value
      if (!commit) return
      title = 'Commit'
      add('Inspect commit', () => w.select(commit))
      copy('Copy commit hash', commit.oid)
      copy('Copy commit message', commit.subject)
      copy('Copy author email', commit.email)
      add('Create branch here…', () => handlers.branch('create', '', commit.oid), !writable(), true)
      add('Check out commit (detached HEAD)', () => handlers.checkout(commit), !writable())
    } else {
      if (selectedText) copy('Copy selection', selectedText)
      if (repository.value) {
        title = repository.value.name
        const group = target.closest<HTMLElement>('[data-group]')?.dataset.group
        if (group) {
          const cached = group === 'staged'
          const paths = status.value.files
            .filter((f) =>
              cached ? !['.', '?'].includes(f.index) : f.worktree !== '.' || f.index === '?',
            )
            .flatMap((f) => (f.oldPath ? [f.oldPath, f.path] : [f.path]))
          add(
            cached ? 'Unstage all files' : 'Stage all files',
            () => handlers.stage(paths, cached),
            !writable() || !paths.length,
          )
        }
        add('Show local changes', () => w.changes(), repository.value.bare)
        add('Show all commits', () => w.historyView())
        add('Refresh repository', () => w.refresh(), loading.value || !!busy.value)
        add('Create branch…', () => handlers.branch('create'), !writable(), true)
        add('Fetch…', () => handlers.remote('fetch'), !writable())
        add('Pull…', () => handlers.remote('pull'), !writable())
        add('Push…', () => handlers.remote('push'), !writable())
        add(
          handlers.terminalVisible.value ? 'Hide terminal' : 'Show terminal',
          handlers.toggleTerminal,
          !writable(),
          true,
        )
        copy('Copy repository path', repository.value.path)
      }
      add('Open repository…', handlers.open, !desktop() || !!busy.value, !!actions.length)
      add('Clone repository…', handlers.clone, !desktop() || !!busy.value)
      add('Preferences…', handlers.settings)
    }
    menu.value = { x, y, title, actions, origin, key: ++key }
  }
  function keyboard(event: KeyboardEvent) {
    if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) open(event)
  }
  watch([activeId, busy], () => {
    menu.value = undefined
  })
  return { menu, open, keyboard, choose }
}
