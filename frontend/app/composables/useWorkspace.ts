import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type {
  AppError,
  Commit,
  Diff,
  Draft,
  GitRef,
  Repository,
  Request,
  Status,
} from '../types/bindings'
import { appError, defaults, desktop, rpc } from '../utils/api'

interface OperationEvent {
  id: string
  kind: string
  text?: string
  result?: unknown
  error?: AppError
}
export function useWorkspace() {
  const preferences = ref({ ...defaults })
  const recent = ref<string[]>([])
  const gitVersion = ref('')
  const gitWarning = ref('')
  const repos = ref<Repository[]>([])
  const activeId = ref('')
  const repository = computed(() => repos.value.find((r) => r.id === activeId.value))
  const status = ref<Status>({
    head: '',
    branch: '',
    upstream: null,
    ahead: 0,
    behind: 0,
    files: [],
    operation: null,
  })
  const commits = ref<Commit[]>([])
  const refs = ref<GitRef[]>([])
  const remotes = ref<string[]>([])
  const selected = ref<Commit | null>(null)
  const mode = ref<'history' | 'changes'>('history')
  const files = ref<string[]>([])
  const message = ref('')
  const selectedPath = ref('')
  const staged = ref(false)
  const diff = ref<Diff | null>(null)
  const source = ref<{ text: string; binary: boolean } | null>(null)
  const sourceMode = ref(false)
  const treeMode = ref(false)
  const search = ref('')
  const draft = ref<Draft>({ subject: '', body: '' })
  const error = ref<AppError | null>(null)
  const loading = ref(false)
  const detailLoading = ref(false)
  const busy = ref('')
  const operationId = ref('')
  const progress = ref('')
  const log = ref<string[]>([])
  const hasMore = ref(false)
  const credentialPrompt = ref<{ id: string; text: string } | null>(null)
  let epoch = 0
  let detailEpoch = 0
  let fileEpoch = 0
  let draftRepo = ''
  let refreshController: AbortController | undefined
  let detailController: AbortController | undefined
  let fileController: AbortController | undefined
  let mutationController: AbortController | undefined
  function abortReads() {
    refreshController?.abort()
    detailController?.abort()
    fileController?.abort()
  }
  let unlisten: UnlistenFn | undefined
  let unlistenPrompt: UnlistenFn | undefined
  let unlistenDismiss: UnlistenFn | undefined
  const pending = new Map<
    string,
    { resolve: (value: unknown) => void; reject: (error: unknown) => void }
  >()
  const early = new Map<string, OperationEvent>()
  function receive(event: OperationEvent) {
    if (event.kind === 'progress') {
      progress.value = event.text ?? ''
      log.value = [...log.value.slice(-199), event.text ?? '']
      return
    }
    const task = pending.get(event.id)
    if (!task) {
      early.set(event.id, event)
      return
    }
    pending.delete(event.id)
    if (event.error) task.reject(event.error)
    else task.resolve(event.result)
  }
  async function initialize() {
    try {
      if (desktop() && !unlisten) {
        unlisten = await listen<OperationEvent>('operation', (e) => receive(e.payload))
        unlistenPrompt = await listen<{ id: string; text: string }>('credential-prompt', (e) => {
          credentialPrompt.value = e.payload
        })
        unlistenDismiss = await listen<{ id: string }>('credential-dismiss', (e) => {
          if (credentialPrompt.value?.id === e.payload.id) credentialPrompt.value = null
        })
      }
      const data = await rpc({ op: 'bootstrap' })
      preferences.value = { ...defaults, ...data.preferences }
      recent.value = data.recent
      gitVersion.value = data.gitVersion ?? ''
      gitWarning.value = data.gitWarning ?? ''
      if (data.gitError) error.value = data.gitError
    } catch (e) {
      error.value = appError(e)
    }
  }
  async function guard<T>(fn: () => Promise<T>, clear = true): Promise<T | undefined> {
    if (clear) error.value = null
    try {
      return await fn()
    } catch (e) {
      if (appError(e).code === 'cancelled') return undefined
      error.value = appError(e)
      return undefined
    }
  }
  async function run<T>(label: string, request: Request): Promise<T | undefined> {
    if (busy.value) return
    busy.value = label
    progress.value = ''
    error.value = null
    try {
      if (request.op === 'stage' || request.op === 'stageHunk') {
        mutationController = new AbortController()
        const result = await rpc(request, mutationController.signal)
        log.value = [...log.value.slice(-199), label + ' completed']
        await refresh()
        return result as T
      }
      const id = await invoke<string>('begin', { request })
      operationId.value = id
      const result = await new Promise<unknown>((resolve, reject) => {
        pending.set(id, { resolve, reject })
        const event = early.get(id)
        if (event) {
          early.delete(id)
          receive(event)
        }
      })
      log.value = [...log.value.slice(-199), `${label} completed`]
      await refresh()
      return result as T
    } catch (e) {
      error.value = appError(e)
      await refresh(false)
      return undefined
    } finally {
      mutationController = undefined
      busy.value = ''
      operationId.value = ''
      progress.value = ''
    }
  }
  async function cancel() {
    mutationController?.abort()
    if (operationId.value) await invoke('cancel', { id: operationId.value })
  }
  async function answerCredential(value: string | null) {
    const prompt = credentialPrompt.value
    credentialPrompt.value = null
    if (prompt) await invoke('answer_prompt', { id: prompt.id, value })
  }
  async function open(path: string) {
    if (busy.value) return
    await guard(async () => {
      const repo = await rpc({ op: 'open', path })
      if (!repos.value.some((r) => r.id === repo.id)) repos.value.push(repo)
      recent.value = [repo.path, ...recent.value.filter((p) => p !== repo.path)].slice(0, 15)
      await activate(repo.id)
    })
  }
  async function home() {
    if (!busy.value) {
      abortReads()
      await saveDraft()
      activeId.value = ''
      ++epoch
      ++detailEpoch
      ++fileEpoch
    }
  }
  async function activate(id: string) {
    if (busy.value) return
    abortReads()
    await saveDraft()
    draftRepo = ''
    activeId.value = id
    selected.value = null
    selectedPath.value = ''
    diff.value = null
    source.value = null
    files.value = []
    commits.value = []
    refs.value = []
    remotes.value = []
    draft.value = { subject: '', body: '' }
    status.value = {
      head: '',
      branch: '',
      upstream: null,
      ahead: 0,
      behind: 0,
      files: [],
      operation: null,
    }
    mode.value = 'history'
    search.value = ''
    treeMode.value = false
    await guard(async () => {
      const loaded = await rpc({ op: 'draft', repo: id, draft: null })
      if (activeId.value !== id) return
      draft.value = loaded
      draftRepo = id
      await refresh()
    })
  }
  async function close(id: string) {
    if (busy.value) return
    if (activeId.value === id) abortReads()
    if (activeId.value === id) await saveDraft()
    await guard(async () => {
      await rpc({ op: 'close', repo: id })
      repos.value = repos.value.filter((r) => r.id !== id)
      if (activeId.value === id) {
        activeId.value = ''
        const next = repos.value.at(-1)
        if (next) await activate(next.id)
      }
    })
  }
  async function trust(trusted: boolean) {
    const repo = repository.value
    if (!repo) return
    await guard(async () => {
      const updated = await rpc({ op: 'trust', repo: repo.id, trusted })
      repos.value = repos.value.map((r) => (r.id === repo.id ? updated : r))
    })
  }
  async function refresh(includeHistory = true) {
    const repo = repository.value
    if (!repo) return
    refreshController?.abort()
    refreshController = new AbortController()
    const signal = refreshController.signal
    const ticket = ++epoch
    loading.value = true
    try {
      const [s, r, h] = await Promise.all([
        rpc({ op: 'status', repo: repo.id }, signal),
        rpc({ op: 'refs', repo: repo.id }, signal),
        includeHistory
          ? rpc({ op: 'history', repo: repo.id, skip: 0, search: search.value }, signal)
          : Promise.resolve(null),
      ])
      if (ticket !== epoch || repo.id !== activeId.value) return
      const refsChanged =
        JSON.stringify(refs.value.map((x) => [x.fullName, x.oid])) !==
          JSON.stringify(r.refs.map((x) => [x.fullName, x.oid])) || status.value.head !== s.head
      status.value = s
      refs.value = r.refs
      remotes.value = r.remotes
      const history =
        h ??
        (refsChanged
          ? await rpc({ op: 'history', repo: repo.id, skip: 0, search: search.value }, signal)
          : null)
      if (ticket !== epoch || repo.id !== activeId.value) return
      if (history) {
        commits.value = history
        hasMore.value = history.length === 100
      }
      if (selectedPath.value && (includeHistory || mode.value === 'changes')) {
        if (mode.value === 'changes') {
          const file = s.files.find((f) => f.path === selectedPath.value)
          if (!file) {
            selectedPath.value = ''
            diff.value = null
            source.value = null
            return
          }
          if (staged.value && ['.', '?'].includes(file.index)) staged.value = false
          else if (!staged.value && file.worktree === '.') staged.value = true
        }
        await loadFile(selectedPath.value, staged.value, true)
      }
    } finally {
      if (ticket === epoch) loading.value = false
    }
  }
  async function more() {
    if (loading.value || !hasMore.value || !repository.value) return
    const repo = repository.value.id
    const ticket = epoch
    loading.value = true
    try {
      const rows = await rpc(
        {
          op: 'history',
          repo,
          skip: commits.value.length,
          search: search.value,
        },
        refreshController?.signal,
      )
      if (repo === activeId.value && ticket === epoch) {
        commits.value.push(...rows)
        hasMore.value = rows.length === 100
      }
    } catch (e) {
      if (appError(e).code !== 'cancelled') error.value = appError(e)
    } finally {
      if (ticket === epoch) loading.value = false
    }
  }
  async function select(commit: Commit) {
    fileController?.abort()
    ++fileEpoch
    selected.value = commit
    mode.value = 'history'
    treeMode.value = false
    sourceMode.value = false
    selectedPath.value = ''
    diff.value = null
    source.value = null
    await details()
  }
  async function details() {
    const repo = repository.value
    const commit = selected.value
    if (!repo || !commit) return
    const snapshot = treeMode.value
    const ticket = ++detailEpoch
    detailController?.abort()
    detailController = new AbortController()
    const signal = detailController.signal
    detailLoading.value = true
    await guard(async () => {
      const result = await rpc({ op: 'commitDetails', repo: repo.id, oid: commit.oid }, signal)
      const paths = snapshot
        ? await rpc({ op: 'tree', repo: repo.id, oid: commit.oid }, signal)
        : result.files
      if (ticket !== detailEpoch || activeId.value !== repo.id) return
      message.value = result.message
      files.value = paths
      const path = paths.includes(selectedPath.value) ? selectedPath.value : paths[0]
      selectedPath.value = ''
      diff.value = null
      source.value = null
      if (path) await loadFile(path, false)
    })
    if (ticket === detailEpoch) detailLoading.value = false
  }
  async function changes() {
    detailController?.abort()
    fileController?.abort()
    mode.value = 'changes'
    selected.value = null
    selectedPath.value = ''
    diff.value = null
    source.value = null
    ++detailEpoch
    ++fileEpoch
    const first = status.value.files.find((f) => f.worktree !== '.') ?? status.value.files[0]
    if (first) await loadFile(first.path, first.worktree === '.')
  }
  async function historyView() {
    if (selected.value) {
      mode.value = 'history'
      await details()
    } else if (commits.value[0]) await select(commits.value[0])
    else {
      mode.value = 'history'
      selectedPath.value = ''
      diff.value = null
      source.value = null
    }
  }
  async function loadFile(path: string, cached: boolean, quiet = false) {
    const repo = repository.value
    if (!repo) return
    fileController?.abort()
    fileController = new AbortController()
    const signal = fileController.signal
    const ticket = ++fileEpoch
    selectedPath.value = path
    if (!quiet) {
      diff.value = null
      source.value = null
    }
    staged.value = cached
    if (!quiet) detailLoading.value = true
    await guard(async () => {
      const oid = mode.value === 'history' ? (selected.value?.oid ?? null) : null
      if (sourceMode.value) {
        const value = await rpc({ op: 'source', repo: repo.id, path, oid: oid ?? '' }, signal)
        if (
          ticket === fileEpoch &&
          activeId.value === repo.id &&
          (source.value?.text !== value.text || source.value?.binary !== value.binary)
        )
          source.value = value
      } else {
        const value = await rpc({ op: 'diff', repo: repo.id, path, staged: cached, oid }, signal)
        if (
          ticket === fileEpoch &&
          activeId.value === repo.id &&
          diff.value?.fingerprint !== value.fingerprint
        )
          diff.value = value
      }
    }, !quiet)
    if (ticket === fileEpoch) detailLoading.value = false
  }
  async function saveDraft() {
    if (activeId.value && draftRepo === activeId.value)
      await rpc({ op: 'draft', repo: draftRepo, draft: { ...draft.value } }).catch((e) => {
        error.value = appError(e)
      })
  }
  async function savePreferences() {
    await guard(() => rpc({ op: 'savePreferences', preferences: { ...preferences.value } }))
  }
  async function hideWarning(key: string) {
    if (preferences.value.hiddenWarnings.includes(key)) return
    preferences.value.hiddenWarnings = [...preferences.value.hiddenWarnings, key]
    try {
      await rpc({ op: 'savePreferences', preferences: { ...preferences.value } })
    } catch (e) {
      preferences.value.hiddenWarnings = preferences.value.hiddenWarnings.filter(
        (value) => value !== key,
      )
      error.value = appError(e)
    }
  }
  async function resetWarnings() {
    const previous = preferences.value.hiddenWarnings
    preferences.value.hiddenWarnings = []
    try {
      await rpc({ op: 'savePreferences', preferences: { ...preferences.value } })
    } catch (e) {
      preferences.value.hiddenWarnings = previous
      error.value = appError(e)
    }
  }
  onMounted(initialize)
  let polling: ReturnType<typeof setInterval> | undefined
  const onFocus = () => {
    if (repository.value && !busy.value) void guard(() => refresh(), false)
  }
  onMounted(() => {
    window.addEventListener('focus', onFocus)
    polling = setInterval(() => {
      if (!document.hidden && repository.value && !busy.value && !loading.value)
        void guard(() => refresh(false), false)
    }, 4000)
  })
  onBeforeUnmount(() => {
    abortReads()
    unlisten?.()
    unlistenPrompt?.()
    unlistenDismiss?.()
    clearInterval(polling)
    window.removeEventListener('focus', onFocus)
  })
  return {
    preferences,
    recent,
    gitVersion,
    gitWarning,
    repos,
    activeId,
    repository,
    status,
    commits,
    refs,
    remotes,
    selected,
    mode,
    files,
    message,
    selectedPath,
    staged,
    diff,
    source,
    sourceMode,
    treeMode,
    search,
    draft,
    error,
    loading,
    detailLoading,
    busy,
    progress,
    log,
    hasMore,
    credentialPrompt,
    answerCredential,
    initialize,
    guard,
    run,
    cancel,
    open,
    home,
    activate,
    close,
    trust,
    refresh,
    more,
    select,
    details,
    changes,
    historyView,
    loadFile,
    saveDraft,
    savePreferences,
    hideWarning,
    resetWarnings,
  }
}
