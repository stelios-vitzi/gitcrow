<script setup lang="ts">
import {
  Bell,
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  ChevronRight,
  Circle,
  Copy,
  FileCode2,
  Files,
  FolderGit2,
  FolderOpen,
  GitBranch,
  GitCommitHorizontal,
  GitFork,
  History,
  LoaderCircle,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  ShieldCheck,
  Tag,
  TerminalSquare,
  X,
  ExternalLink,
  PanelBottomClose,
  Columns2,
  Rows3,
} from '@lucide/vue'
import { open as chooseFolder } from '@tauri-apps/plugin-dialog'
import type { Commit, Repository } from './types/bindings'
import { pathTree } from './utils/tree'
import { desktop } from './utils/api'
import TerminalPane from './components/TerminalPane.vue'
const w = useWorkspace()
const {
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
} = w
const modal = ref<'' | 'clone' | 'settings' | 'branch' | 'remote' | 'identity' | 'notices'>('')
const terminalVisible = ref(false)
const terminalPane = ref<InstanceType<typeof TerminalPane>>()
const {
  menu: contextMenu,
  open: openContextMenu,
  keyboard: contextKeyboard,
  choose: chooseContextAction,
} = useWorkspaceContext(w, {
  branch: branchDialog,
  checkout: checkoutCommit,
  remote: remoteDialog,
  stage,
  external,
  open: openRepository,
  clone: () => {
    modal.value = 'clone'
  },
  settings: () => {
    modal.value = 'settings'
  },
  closeDialog: () => {
    if (credentialPrompt.value) return answerCredential(null)
    if (showError.value) error.value = null
    else modal.value = ''
  },
  toggleLayout,
  toggleTerminal,
  terminalVisible,
  terminal: terminalPane,
})
const bottomTab = ref<'terminal' | 'log'>('terminal')
const palettes = [
  { id: 'graphite', name: 'Graphite', description: 'Neutral charcoal with soft iris accents' },
  { id: 'ink', name: 'Ink', description: 'Deep slate with clear blue accents' },
  { id: 'stone', name: 'Stone', description: 'Warm gray with muted gold accents' },
] as const
const palette = ref<string>('graphite')
function setPalette(value: string) {
  palette.value = value
  document.documentElement.dataset.palette = value
  try {
    localStorage.setItem('vijigit-palette', value)
  } catch {
    /* Storage may be unavailable. */
  }
}
const cloneUrl = ref('')
const cloneParent = ref('')
const cloneName = ref('')
const cloneConsent = ref(false)
const branchAction = ref('create')
const branchName = ref('')
const branchTarget = ref('')
const deleteConfirmed = ref(false)
const remoteAction = ref('fetch')
const chosenRemote = ref('')
const remoteBranch = ref('')
const identityName = ref('')
const identityEmail = ref('')
const credentialValue = ref('')
const { credentialPrompt } = w
function openIdentity() {
  error.value = null
  modal.value = 'identity'
}
function toggleTerminal() {
  terminalVisible.value = !terminalVisible.value
  bottomTab.value = 'terminal'
}
function openTerminal() {
  terminalVisible.value = true
  bottomTab.value = 'terminal'
}
function toggleLayout() {
  preferences.value.diffLayout = preferences.value.diffLayout === 'split' ? 'unified' : 'split'
  void w.savePreferences()
}
async function revokeTrust() {
  terminalVisible.value = false
  await w.trust(false)
}
async function answerCredential(value: string | null) {
  credentialValue.value = ''
  await w.answerCredential(value)
}
const query = ref('')
const errorWarningKey = computed(() =>
  error.value ? `error:${error.value.code}:${error.value.message}` : '',
)
const warningHidden = (key: string) => preferences.value.hiddenWarnings.includes(key)
const showError = computed(
  () =>
    !!error.value &&
    !busy.value &&
    !modal.value &&
    !credentialPrompt.value &&
    !warningHidden(errorWarningKey.value),
)
const errorTitle = computed(() =>
  error.value?.code === 'diverged'
    ? 'Branches have diverged'
    : error.value?.code === 'locked'
      ? 'Repository is busy'
      : 'Could not complete the action',
)
const notices = computed(() =>
  [
    ...(gitWarning.value
      ? [{ key: 'git-version', text: gitWarning.value, action: 'settings' }]
      : []),
    ...(repository.value && !repository.value.trusted
      ? [
          {
            key: 'inspection-mode',
            text: 'Trust this repository to enable Git operations, configured hooks, and terminals.',
            action: 'trust',
          },
        ]
      : []),
    ...(status.value.operation && repository.value
      ? [
          {
            key: 'operation:' + status.value.operation,
            text:
              status.value.operation +
              '. Resolve conflicts and continue or abort using the terminal. Changes are preserved.',
            action: 'terminal',
          },
        ]
      : []),
  ].filter((notice) => !warningHidden(notice.key)),
)
async function noticeAction(action: string) {
  if (action === 'settings') modal.value = 'settings'
  else if (action === 'trust') await w.trust(true)
  else {
    modal.value = ''
    openTerminal()
  }
}
const stagedFiles = computed(() => status.value.files.filter((f) => !['.', '?'].includes(f.index)))
const unstagedFiles = computed(() =>
  status.value.files.filter((f) => f.worktree !== '.' || f.index === '?'),
)
const localBranches = computed(() => refs.value.filter((r) => r.kind === 'local'))
const remoteBranches = computed(() => refs.value.filter((r) => r.kind === 'remote'))
const tags = computed(() => refs.value.filter((r) => r.kind === 'tag'))
const branchNodes = (kind: string) =>
  pathTree(
    refs.value
      .filter((r) => r.kind === kind)
      .map((r) => ({
        path: r.fullName.replace(
          kind === 'local'
            ? /^refs\/heads\//
            : kind === 'remote'
              ? /^refs\/remotes\//
              : /^refs\/tags\//,
          '',
        ),
        key: r.fullName,
        current: r.current,
      })),
  )
const localTree = computed(() => branchNodes('local'))
const remoteTree = computed(() => branchNodes('remote'))
const tagTree = computed(() => branchNodes('tag'))
const fileTree = computed(() => pathTree(files.value.map((path) => ({ path, key: path }))))
function selectRef(key: string) {
  if (key.startsWith('refs/heads/')) void switchBranch(key.slice('refs/heads/'.length))
  else if (key.startsWith('refs/remotes/')) branchDialog('track', key.slice('refs/remotes/'.length))
  else {
    const ref = refs.value.find((r) => r.fullName === key)
    const commit = commits.value.find((c) => c.oid === ref?.oid)
    if (commit) void w.select(commit)
  }
}
function commitTab(snapshot: boolean) {
  if (treeMode.value === snapshot) return
  sourceMode.value = snapshot
  treeMode.value = snapshot
}
const canWrite = computed(
  () => !!repository.value?.trusted && !repository.value?.bare && !busy.value,
)
const canCommit = computed(
  () =>
    canWrite.value &&
    stagedFiles.value.length > 0 &&
    !!draft.value.subject.trim() &&
    !status.value.operation &&
    !status.value.files.some((f) => f.conflict),
)
const style = computed(() => ({
  '--font-size': `${preferences.value.fontSize}px`,
  '--sidebar': `${preferences.value.sidebarWidth}px`,
  '--detail-height': `${preferences.value.detailHeight}px`,
}))
let searchTimer: ReturnType<typeof setTimeout> | undefined
let draftTimer: ReturnType<typeof setTimeout> | undefined
watch(query, (value) => {
  clearTimeout(searchTimer)
  searchTimer = setTimeout(() => {
    search.value = value
    if (repository.value) void w.guard(() => w.refresh())
  }, 250)
})
watch(
  () => [draft.value.subject, draft.value.body],
  () => {
    clearTimeout(draftTimer)
    draftTimer = setTimeout(() => {
      void w.saveDraft()
    }, 450)
  },
)
watch(activeId, () => {
  terminalVisible.value = false
  query.value = ''
})
watch(sourceMode, () => {
  if (selectedPath.value) void w.loadFile(selectedPath.value, staged.value)
})
watch(treeMode, () => {
  if (mode.value === 'history' && selected.value) void w.details()
})
async function openRepository() {
  if (!desktop() || busy.value) return
  await w.guard(async () => {
    const path = await chooseFolder({
      directory: true,
      multiple: false,
      title: 'Open a Git repository',
    })
    if (path) await w.open(path)
  })
}
async function chooseCloneParent() {
  await w.guard(async () => {
    const path = await chooseFolder({
      directory: true,
      multiple: false,
      title: 'Choose clone parent folder',
    })
    if (path) cloneParent.value = path
  })
}
async function clone() {
  const destination = `${cloneParent.value.replace(/[\\/]$/, '')}/${cloneName.value}`
  modal.value = ''
  const repo = await w.run<Repository>('Clone repository', {
    op: 'clone',
    url: cloneUrl.value,
    destination,
  })
  if (repo) {
    if (!repos.value.some((r) => r.id === repo.id)) repos.value.push(repo)
    await w.activate(repo.id)
  }
}
async function stage(paths: string[], unstage = false) {
  if (repository.value && canWrite.value)
    await w.run(unstage ? 'Unstage files' : 'Stage files', {
      op: 'stage',
      repo: repository.value.id,
      paths: [
        ...new Set(
          paths.flatMap((path) => {
            if (!unstage && status.value.files.some((f) => f.oldPath === path && f.index === 'R'))
              return []
            const file = status.value.files.find((f) => f.path === path)
            return file?.oldPath && (unstage || file.index !== 'R') ? [file.oldPath, path] : [path]
          }),
        ),
      ],
      unstage,
    })
}
async function hunk(index: number) {
  if (repository.value && diff.value)
    await w.run(staged.value ? 'Unstage hunk' : 'Stage hunk', {
      op: 'stageHunk',
      repo: repository.value.id,
      path: selectedPath.value,
      staged: staged.value,
      index,
      fingerprint: diff.value.fingerprint,
    })
}
async function commit() {
  if (!canCommit.value || !repository.value) return
  const hadSubject = draft.value.subject
  await w.saveDraft()
  await w.run('Commit', { op: 'commit', repo: repository.value.id, ...draft.value })
  if (!error.value && draft.value.subject === hadSubject) {
    draft.value = { subject: '', body: '' }
    await w.saveDraft()
  }
  if (error.value?.code === 'identity') modal.value = 'identity'
}
function branchDialog(action: string, name = '', target = '') {
  branchAction.value = action
  branchName.value = name
  branchTarget.value = action === 'track' ? name.split('/').slice(1).join('/') : target
  deleteConfirmed.value = false
  modal.value = 'branch'
}
async function branch() {
  if (!repository.value) return
  modal.value = ''
  await w.run('Update branch', {
    op: 'branch',
    repo: repository.value.id,
    action: branchAction.value,
    name: branchName.value,
    target: branchTarget.value,
  })
}
async function checkoutCommit(commit: Commit) {
  if (!repository.value || !canWrite.value) return
  await w.run('Check out commit ' + commit.oid.slice(0, 7), {
    op: 'branch',
    repo: repository.value.id,
    action: 'checkout',
    name: commit.oid,
    target: '',
  })
}
async function switchBranch(name: string) {
  if (repository.value && canWrite.value)
    await w.run('Switch branch', {
      op: 'branch',
      repo: repository.value.id,
      action: 'switch',
      name,
      target: '',
    })
}
function remoteDialog(action: string) {
  remoteAction.value = action
  chosenRemote.value = remotes.value.includes('origin') ? 'origin' : (remotes.value[0] ?? '')
  remoteBranch.value = ''
  modal.value = 'remote'
}
async function remote() {
  if (!repository.value) return
  modal.value = ''
  await w.run(`${remoteAction.value[0]!.toUpperCase()}${remoteAction.value.slice(1)}`, {
    op: 'remote',
    repo: repository.value.id,
    action: remoteAction.value,
    remote: chosenRemote.value,
    branch: remoteBranch.value,
  })
}
async function identity() {
  if (!repository.value) return
  await w.guard(() => rpcIdentity())
  if (!error.value) modal.value = ''
}
async function rpcIdentity() {
  const { rpc } = await import('./utils/api')
  return rpc({
    op: 'identity',
    repo: repository.value!.id,
    name: identityName.value,
    email: identityEmail.value,
  })
}
async function external(editor: boolean, path = selectedPath.value) {
  if (repository.value)
    await w.guard(async () => {
      const { rpc } = await import('./utils/api')
      await rpc({
        op: 'openExternal',
        repo: repository.value!.id,
        editor,
        path: editor && path ? path : null,
      })
    })
}
async function saveSettings() {
  await w.savePreferences()
  if (!error.value) {
    modal.value = ''
    await w.initialize()
  }
}
function resize(kind: 'sidebar' | 'detail', event: PointerEvent) {
  event.preventDefault()
  const startX = event.clientX
  const startY = event.clientY
  const initial =
    kind === 'sidebar' ? preferences.value.sidebarWidth : preferences.value.detailHeight
  const move = (e: PointerEvent) => {
    if (kind === 'sidebar')
      preferences.value.sidebarWidth = Math.round(
        Math.min(360, Math.max(180, initial + e.clientX - startX)),
      )
    else
      preferences.value.detailHeight = Math.round(
        Math.min(window.innerHeight * 0.7, Math.max(180, initial + startY - e.clientY)),
      )
  }
  const up = () => {
    window.removeEventListener('pointermove', move)
    window.removeEventListener('pointerup', up)
    void w.savePreferences()
  }
  window.addEventListener('pointermove', move)
  window.addEventListener('pointerup', up)
}
function keyboard(event: KeyboardEvent) {
  if (!(event.ctrlKey || event.metaKey)) return
  if (event.key.toLowerCase() === 'o') {
    event.preventDefault()
    void openRepository()
  } else if (event.key === 'Enter') {
    event.preventDefault()
    void commit()
  } else if (event.key === ',') {
    event.preventDefault()
    modal.value = 'settings'
  } else if (event.key === '`' && canWrite.value) {
    event.preventDefault()
    terminalVisible.value = !terminalVisible.value
  }
}
onMounted(() => {
  window.addEventListener('keydown', keyboard)
  try {
    const saved = localStorage.getItem('vijigit-palette')
    setPalette(palettes.some((p) => p.id === saved) ? saved! : 'graphite')
  } catch {
    setPalette('graphite')
  }
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', keyboard)
  clearTimeout(searchTimer)
  clearTimeout(draftTimer)
})
</script>

<template>
  <div
    class="app-shell"
    :class="{ compact: preferences.density === 'compact' }"
    :style="style"
    @contextmenu="openContextMenu"
    @keydown="contextKeyboard"
  >
    <header class="titlebar">
      <a class="brand" href="#" aria-label="VijiGit home" @click.prevent="w.home"
        ><span class="brand-mark"><GitFork :size="21" /></span
        ><span>Viji<span class="brand-light">Git</span></span
        ><span class="version">alpha</span></a
      >
      <div class="repo-tabs" aria-label="Open repositories">
        <div
          v-for="repo in repos"
          :key="repo.id"
          :data-repo-id="repo.id"
          :class="['repo-tab', { active: repo.id === activeId }]"
        >
          <button :title="repo.path" @click="w.activate(repo.id)">
            <FolderGit2 :size="14" />{{ repo.name }}</button
          ><button
            class="tab-close"
            :aria-label="`Close ${repo.name}`"
            :disabled="!!busy"
            @click="w.close(repo.id)"
          >
            <X :size="12" />
          </button>
        </div>
        <button
          class="icon-button"
          aria-label="Open repository"
          title="Open repository · Ctrl/⌘ O"
          @click="openRepository"
        >
          <Plus :size="17" />
        </button>
      </div>
      <div class="palette-switcher" role="group" aria-label="Color palette">
        <button
          v-for="option in palettes"
          :key="option.id"
          :data-palette="option.id"
          :aria-pressed="palette === option.id"
          :aria-label="`${option.name} palette`"
          :title="`${option.name}: ${option.description}`"
          @click="setPalette(option.id)"
        >
          <span class="palette-dot" /><span class="palette-name">{{ option.name }}</span>
        </button>
      </div>
      <button
        class="icon-button"
        aria-label="Settings"
        title="Settings · Ctrl/⌘ ,"
        @click="modal = 'settings'"
      >
        <Settings2 :size="18" />
      </button>
    </header>
    <main v-if="!repository" class="welcome">
      <div class="welcome-content">
        <div class="welcome-symbol"><GitFork :size="42" stroke-width="1.4" /></div>
        <h1>A little clarity.<br />A better commit.</h1>
        <p>Your branches, your changes, your next move.<br />A quiet place to work with Git.</p>
        <div class="welcome-actions">
          <button class="primary" :disabled="!desktop()" @click="openRepository">
            <FolderOpen :size="17" />Open repository</button
          ><button class="subtle" :disabled="!desktop()" @click="modal = 'clone'">
            <Copy :size="16" />Clone repository
          </button>
        </div>
        <p v-if="!desktop()" class="preview-note">
          Browser preview · Run <code>npm run dev</code> to access local repositories in the desktop
          app.
        </p>
        <div v-if="recent.length" class="recent">
          <h2>Pick up where you left off</h2>
          <button v-for="path in recent" :key="path" @click="w.open(path)">
            <FolderGit2 :size="18" /><span
              ><strong>{{ path.split(/[\\/]/).pop() }}</strong
              ><small>{{ path }}</small></span
            ><ChevronRight :size="15" />
          </button>
        </div>
      </div>
      <div class="welcome-graph" aria-hidden="true">
        <svg viewBox="0 0 360 520">
          <defs>
            <linearGradient id="fade" x1="0" y1="0" x2="0" y2="1">
              <stop stop-color="#73c9b8" stop-opacity="0" />
              <stop offset=".4" stop-color="#73c9b8" stop-opacity=".6" />
              <stop offset="1" stop-color="#73c9b8" stop-opacity="0" />
            </linearGradient>
          </defs>
          <path d="M140 0V520" stroke="url(#fade)" />
          <path
            d="M140 100C140 160 230 130 230 200V320C230 380 140 350 140 420"
            stroke="#c0a1df"
            opacity=".5"
          />
          <path d="M140 220C140 260 70 250 70 310V430" stroke="#ddb779" opacity=".4" />
          <g fill="#73c9b8">
            <circle cx="140" cy="100" r="6" />
            <circle cx="140" cy="220" r="6" />
            <circle cx="140" cy="330" r="6" />
            <circle cx="140" cy="420" r="6" />
          </g>
          <g fill="#c0a1df">
            <circle cx="230" cy="200" r="6" />
            <circle cx="230" cy="290" r="6" />
          </g>
          <circle cx="70" cy="350" r="6" fill="#ddb779" />
        </svg>
      </div>
    </main>

    <template v-else>
      <nav class="toolbar" aria-label="Repository actions">
        <button
          class="branch-select"
          :disabled="!canWrite"
          @click="branchDialog('switch', status.branch)"
        >
          <GitBranch :size="17" /><strong>{{ status.branch || 'Reading repository…' }}</strong
          ><ChevronDown :size="13" /></button
        ><span class="toolbar-divider" /><button
          :disabled="!canWrite"
          @click="remoteDialog('fetch')"
          data-action="fetch"
        >
          <RefreshCw :size="16" />Fetch</button
        ><button :disabled="!canWrite" data-action="pull" @click="remoteDialog('pull')">
          <ArrowDown :size="17" />Pull<span v-if="status.behind" class="count">{{
            status.behind
          }}</span></button
        ><button :disabled="!canWrite" data-action="push" @click="remoteDialog('push')">
          <ArrowUp :size="17" />Push<span v-if="status.ahead" class="count">{{
            status.ahead
          }}</span></button
        ><span class="toolbar-spacer" /><button
          :disabled="!canWrite"
          title="Open embedded terminal"
          @click="toggleTerminal"
        >
          <TerminalSquare :size="17" /><span class="hide-narrow">Terminal</span></button
        ><button
          class="icon-button"
          :disabled="loading"
          aria-label="Refresh repository"
          @click="w.guard(() => w.refresh())"
        >
          <RefreshCw :size="16" />
        </button>
      </nav>
      <div class="workspace">
        <aside class="sidebar">
          <div class="sidebar-repo">
            <FolderGit2 :size="18" /><span
              ><strong>{{ repository.name }}</strong
              ><small :title="repository.path">{{
                repository.bare ? 'Bare · history only' : repository.path
              }}</small></span
            >
          </div>
          <button
            :class="['nav-item', { active: mode === 'changes' }]"
            :disabled="repository.bare"
            @click="w.changes"
          >
            <Files :size="16" />Local changes<span v-if="status.files.length" class="count">{{
              status.files.length
            }}</span
            ><span v-else class="clean-dot" />
          </button>
          <button :class="['nav-item', { active: mode === 'history' }]" @click="w.historyView">
            <History :size="16" />All commits
          </button>
          <section class="sidebar-section">
            <header>
              <span
                >Branches <small>{{ localBranches.length }}</small></span
              ><button
                class="icon-button"
                aria-label="Create branch"
                :disabled="!canWrite"
                @click="branchDialog('create')"
              >
                <Plus :size="14" />
              </button>
            </header>
            <RepositoryTree
              :nodes="localTree"
              kind="local"
              :disabled="!canWrite"
              @select="selectRef"
            />
            <p v-if="!localBranches.length" class="sidebar-empty">No branches yet</p>
          </section>
          <section class="sidebar-section">
            <header>
              <span
                >Remotes <small>{{ remoteBranches.length }}</small></span
              >
            </header>
            <RepositoryTree
              :nodes="remoteTree"
              kind="remote"
              :disabled="!canWrite"
              @select="selectRef"
            />
            <p v-if="!remoteBranches.length" class="sidebar-empty">No remote branches</p>
          </section>
          <section class="sidebar-section">
            <header>
              <span
                >Tags <small>{{ tags.length }}</small></span
              >
            </header>
            <RepositoryTree :nodes="tagTree" kind="tag" @select="selectRef" />
            <p v-if="!tags.length" class="sidebar-empty">No tags</p>
          </section>
          <div class="sidebar-bottom">
            <button class="nav-item" @click="openRepository">
              <FolderOpen :size="16" />Open repository</button
            ><button class="nav-item" @click="modal = 'clone'">
              <Copy :size="15" />Clone repository</button
            ><button class="nav-item" @click="modal = 'settings'">
              <Settings2 :size="15" />Preferences
            </button>
          </div>
        </aside>
        <div
          class="resize-handle vertical"
          role="separator"
          aria-label="Resize sidebar"
          @pointerdown="resize('sidebar', $event)"
        />
        <section class="main-pane">
          <div v-if="mode === 'history'" class="history-area">
            <header class="section-toolbar">
              <div class="section-title">
                All commits<span class="muted">{{ commits.length }}{{ hasMore ? '+' : '' }}</span>
              </div>
              <label class="search"
                ><Search :size="14" /><input
                  v-model="query"
                  placeholder="Search commit messages…"
                  aria-label="Search commit messages" /><button
                  v-if="query"
                  class="icon-button"
                  aria-label="Clear search"
                  @click="query = ''"
                >
                  <X :size="12" /></button
              ></label>
            </header>
            <HistoryView
              :commits="commits"
              :selected="selected?.oid ?? ''"
              :loading="loading"
              :has-more="hasMore"
              :compact="preferences.density === 'compact'"
              @select="w.select"
              @checkout="checkoutCommit"
              @more="w.more"
            />
          </div>
          <div
            v-if="mode === 'history'"
            class="resize-handle horizontal"
            role="separator"
            aria-label="Resize commit detail"
            @pointerdown="resize('detail', $event)"
          />
          <div
            :class="[
              'detail-area',
              { expanded: mode === 'changes', idle: mode === 'history' && !selected },
            ]"
          >
            <aside v-if="mode === 'changes'" class="change-list">
              <header class="section-toolbar">
                <strong>Working tree</strong
                ><span class="muted"
                  >{{ status.files.length }}
                  {{ status.files.length === 1 ? 'file' : 'files' }}</span
                >
              </header>
              <div class="change-groups">
                <section
                  v-for="group in [
                    { title: 'Unstaged', entries: unstagedFiles, cached: false },
                    { title: 'Staged', entries: stagedFiles, cached: true },
                  ]"
                  :key="group.title"
                >
                  <header
                    class="file-group-header"
                    :data-group="group.cached ? 'staged' : 'unstaged'"
                  >
                    <span
                      >{{ group.title }} <small>{{ group.entries.length }}</small></span
                    ><button
                      class="text-button"
                      :disabled="!canWrite || !group.entries.length"
                      @click="
                        stage(
                          group.entries.map((f) => f.path),
                          group.cached,
                        )
                      "
                    >
                      {{ group.cached ? 'Unstage all' : 'Stage all' }}
                    </button>
                  </header>
                  <div
                    v-for="file in group.entries"
                    :key="file.path"
                    :data-file-path="file.path"
                    :data-cached="group.cached"
                    :class="[
                      'file-row',
                      { active: selectedPath === file.path && staged === group.cached },
                    ]"
                  >
                    <button
                      :title="file.oldPath ? `${file.oldPath} → ${file.path}` : file.path"
                      @click="w.loadFile(file.path, group.cached)"
                      @dblclick="canWrite && !file.conflict && stage([file.path], group.cached)"
                    >
                      <span
                        :class="['file-status', { conflict: file.conflict }]"
                        :data-status="group.cached ? file.index : file.worktree"
                        >{{
                          file.conflict
                            ? '!'
                            : group.cached
                              ? file.index
                              : file.worktree === '?'
                                ? 'U'
                                : file.worktree
                        }}</span
                      ><span class="truncate">{{ file.path }}</span></button
                    ><button
                      class="stage-toggle"
                      :disabled="!canWrite || file.conflict"
                      :aria-label="`${group.cached ? 'Unstage' : 'Stage'} ${file.path}`"
                      @click="
                        stage(file.oldPath ? [file.oldPath, file.path] : [file.path], group.cached)
                      "
                    >
                      {{ group.cached ? '−' : '+' }}
                    </button>
                  </div>
                  <p v-if="!group.entries.length" class="file-empty">
                    {{
                      group.cached ? 'Stage changes to prepare a commit.' : 'Working tree is clean.'
                    }}
                  </p>
                </section>
              </div>
              <form class="commit-form" @submit.prevent="commit">
                <label for="commit-subject">Commit message</label
                ><input
                  id="commit-subject"
                  v-model="draft.subject"
                  placeholder="A short, meaningful summary"
                  :disabled="!canWrite"
                  maxlength="500"
                /><textarea
                  v-model="draft.body"
                  aria-label="Commit description"
                  placeholder="Description (optional)"
                  :disabled="!canWrite"
                  rows="4"
                />
                <footer>
                  <span class="muted">{{ stagedFiles.length }} staged</span
                  ><span class="muted">{{ draft.subject.length }}</span>
                </footer>
                <button class="primary commit-button" :disabled="!canCommit">
                  <GitCommitHorizontal :size="17" />Commit to {{ status.branch }}<kbd>⌘/Ctrl ↵</kbd>
                </button>
              </form>
            </aside>
            <aside v-else-if="selected" class="commit-detail">
              <header class="commit-meta">
                <span class="hash">{{ selected.oid.slice(0, 10) }}</span>
                <h2>{{ selected.subject }}</h2>
                <p>
                  {{ selected.author }}
                  <span class="muted">{{ new Date(selected.date).toLocaleString() }}</span>
                </p>
                <pre v-if="message.trim() !== selected.subject.trim()">{{
                  message.split('\n').slice(1).join('\n').trim()
                }}</pre>
              </header>
              <div class="commit-tabs" role="tablist" aria-label="Commit files">
                <button
                  role="tab"
                  :aria-selected="!treeMode"
                  :class="{ active: !treeMode }"
                  @click="commitTab(false)"
                >
                  Changes
                </button>
                <button
                  role="tab"
                  :aria-selected="treeMode"
                  :class="{ active: treeMode }"
                  @click="commitTab(true)"
                >
                  Snapshot
                </button>
              </div>
              <div class="file-group-header">
                <span
                  >{{ treeMode ? 'Repository files' : 'Changed files' }}
                  <small>{{ files.length }}</small></span
                >
              </div>
              <div class="commit-files">
                <RepositoryTree
                  :nodes="fileTree"
                  kind="file"
                  :selected="selectedPath"
                  @select="w.loadFile($event, false)"
                />
                <p v-if="!files.length" class="file-empty">
                  No file changes against the first parent.
                </p>
              </div>
            </aside>
            <div v-if="selectedPath" class="code-pane">
              <header class="code-toolbar">
                <span class="truncate"><FileCode2 :size="14" />{{ selectedPath }}</span>
                <div class="segmented">
                  <button :class="{ active: !sourceMode }" @click="sourceMode = false">Diff</button
                  ><button :class="{ active: sourceMode }" @click="sourceMode = true">
                    Source
                  </button>
                </div>
                <button
                  class="icon-button"
                  :aria-label="
                    preferences.diffLayout === 'split' ? 'Unified diff' : 'Side-by-side diff'
                  "
                  @click="toggleLayout"
                >
                  <Columns2 v-if="preferences.diffLayout !== 'split'" :size="15" /><Rows3
                    v-else
                    :size="15"
                  /></button
                ><button
                  class="icon-button"
                  :disabled="!canWrite"
                  aria-label="Open file in external editor"
                  @click="external(true)"
                >
                  <ExternalLink :size="14" />
                </button>
              </header>
              <div class="code-content" :aria-busy="detailLoading">
                <SourceView
                  v-if="sourceMode && source"
                  :text="source.text"
                  :path="selectedPath"
                  :binary="source.binary"
                /><DiffView
                  v-else-if="!sourceMode && diff"
                  :diff="diff"
                  :path="selectedPath"
                  :split="preferences.diffLayout === 'split'"
                  :can-stage="mode === 'changes' && canWrite"
                  :staged="staged"
                  @hunk="hunk"
                />
                <div v-else class="viewer-empty">
                  {{ detailLoading ? 'Reading file…' : 'Select a view to inspect this file.' }}
                </div>
              </div>
            </div>
            <div v-else class="detail-empty">
              <GitCommitHorizontal :size="32" stroke-width="1.2" />
              <h2>{{ mode === 'changes' ? 'A clean slate.' : 'The story behind the change.' }}</h2>
              <p>
                {{
                  mode === 'changes'
                    ? 'Your working tree is clean. Changes will appear here.'
                    : 'Select a commit to explore its files and diff.'
                }}
              </p>
            </div>
          </div>
          <section v-if="terminalVisible" class="bottom-pane">
            <header>
              <div class="bottom-tabs">
                <button
                  :class="{ active: bottomTab === 'terminal' }"
                  @click="bottomTab = 'terminal'"
                >
                  Terminal</button
                ><button :class="{ active: bottomTab === 'log' }" @click="bottomTab = 'log'">
                  Operation log
                </button>
              </div>
              <button
                class="icon-button"
                :disabled="!canWrite"
                aria-label="Open external terminal"
                @click="external(false)"
              >
                <ExternalLink :size="14" /></button
              ><button
                class="icon-button"
                aria-label="Close terminal pane"
                @click="terminalVisible = false"
              >
                <PanelBottomClose :size="15" />
              </button>
            </header>
            <TerminalPane
              ref="terminalPane"
              v-if="repository.trusted"
              v-show="bottomTab === 'terminal'"
              :key="repository.id"
              :repo="repository.id"
              @error="(message) => (error = { code: 'terminal', message })"
            />
            <pre v-else-if="bottomTab === 'log'" class="operation-log">{{
              log.join('\n') || 'Operations will appear here.'
            }}</pre>
            <p v-else class="file-empty">Trust this repository to open a terminal.</p>
          </section>
        </section>
      </div>
    </template>

    <footer v-if="repository || busy || notices.length" class="statusbar">
      <div class="statusbar-left">
        <span v-if="repository" class="repository-status"
          ><Circle :size="7" fill="currentColor" />{{
            repository.trusted ? 'Trusted repository' : 'Inspection mode'
          }}</span
        >
        <span v-if="status.upstream && repository" class="upstream-status truncate"
          >{{ status.upstream }}
          <span class="muted">↑ {{ status.ahead }} ↓ {{ status.behind }}</span></span
        >
      </div>
      <div class="processing-status" role="status" aria-live="polite" :title="progress || busy">
        <LoaderCircle v-if="busy || loading || detailLoading" class="spin" :size="12" />
        <span class="truncate">{{
          busy
            ? progress
              ? busy + ': ' + progress
              : busy + '…'
            : detailLoading
              ? 'Reading file…'
              : loading
                ? 'Refreshing…'
                : 'Up to date'
        }}</span>
        <button v-if="busy" @click="w.cancel">Cancel</button>
      </div>
      <div class="statusbar-right">
        <span class="git-version">{{ gitVersion }}</span>
        <button
          v-if="notices.length"
          class="text-button"
          aria-label="Notifications"
          @click="modal = 'notices'"
        >
          <Bell :size="12" />{{ notices.length }}
        </button>
        <button
          v-if="repository"
          class="icon-button"
          :disabled="loading || !!busy"
          aria-label="Refresh repository"
          @click="w.guard(() => w.refresh())"
        >
          <RefreshCw :size="12" />
        </button>
      </div>
    </footer>

    <AppModal
      v-if="showError && error"
      :title="errorTitle"
      class="error-dialog"
      @close="error = null"
    >
      <div class="modal-form">
        <p role="alert" class="error-message">{{ error.message }}</p>
        <WarningChoice :warning-key="errorWarningKey" @hide="w.hideWarning" />
        <footer>
          <button v-if="error.code === 'identity'" class="subtle" @click="openIdentity">
            Set identity
          </button>
          <button class="primary" aria-label="Dismiss error" @click="error = null">Close</button>
        </footer>
      </div>
    </AppModal>
    <AppModal v-if="modal === 'notices'" title="Notifications" @close="modal = ''">
      <div class="modal-form">
        <section
          v-for="notice in notices"
          :key="notice.key"
          class="notice-item"
          :data-notice="notice.key"
        >
          <p>{{ notice.text }}</p>
          <div class="notice-actions">
            <WarningChoice :warning-key="notice.key" @hide="w.hideWarning" />
            <button
              class="subtle small"
              :disabled="notice.action === 'terminal' && !canWrite"
              @click="noticeAction(notice.action)"
            >
              {{
                notice.action === 'trust'
                  ? 'Trust repository'
                  : notice.action === 'settings'
                    ? 'Preferences'
                    : 'Open terminal'
              }}
            </button>
          </div>
        </section>
        <p v-if="!notices.length" class="muted">No notifications.</p>
      </div>
    </AppModal>

    <AppModal v-if="modal === 'clone'" title="Clone a repository" @close="modal = ''"
      ><form class="modal-form" @submit.prevent="clone">
        <label
          >Repository URL<input
            v-model="cloneUrl"
            required
            placeholder="https://github.com/you/project.git" /></label
        ><label
          >Parent folder
          <div class="input-action">
            <input v-model="cloneParent" required placeholder="Choose a folder" /><button
              type="button"
              class="subtle"
              @click="chooseCloneParent"
            >
              Browse
            </button>
          </div></label
        ><label
          >Directory name<input
            v-model="cloneName"
            required
            pattern="[^/\\:.]+"
            placeholder="project" /></label
        ><label class="checkbox-label"
          ><input v-model="cloneConsent" type="checkbox" required /><span
            >I trust this source. Cloning checks out files using my Git configuration.</span
          ></label
        >
        <p class="muted">
          Uses your credential helper or SSH agent. Do not include passwords in the URL.
        </p>
        <footer>
          <button type="button" class="subtle" @click="modal = ''">Cancel</button
          ><button class="primary" :disabled="!cloneConsent || !!busy">
            <Copy :size="15" />Clone repository
          </button>
        </footer>
      </form></AppModal
    >
    <AppModal v-if="modal === 'settings'" title="Preferences" @close="modal = ''"
      ><form class="modal-form settings-form" @submit.prevent="saveSettings">
        <div class="form-grid">
          <label
            >Density<select v-model="preferences.density">
              <option value="comfortable">Comfortable</option>
              <option value="compact">Compact</option>
            </select></label
          ><label
            >Font size<input
              v-model.number="preferences.fontSize"
              type="number"
              min="10"
              max="20"
              required
          /></label>
        </div>
        <label
          >Diff layout<select v-model="preferences.diffLayout">
            <option value="unified">Unified</option>
            <option value="split">Side by side</option>
          </select></label
        ><label
          >Git executable<input v-model="preferences.gitPath" required placeholder="git" /></label
        ><label
          >Terminal shell<input
            v-model="preferences.shell"
            placeholder="Automatic: Git Bash / login shell" /></label
        ><label
          >External editor executable<input
            v-model="preferences.editor"
            placeholder="Absolute path to your editor executable"
        /></label>
        <p class="muted">
          Executable paths are used directly, without command-line arguments. Preferences are stored
          locally.
        </p>
        <button
          type="button"
          class="text-button"
          :disabled="!preferences.hiddenWarnings.length"
          @click="w.resetWarnings"
        >
          Show all warnings again ({{ preferences.hiddenWarnings.length }} hidden)
        </button>
        <button
          v-if="repository && !repository.trusted"
          type="button"
          class="text-button"
          @click="w.trust(true)"
        >
          Trust {{ repository.name }}
        </button>
        <button v-if="repository?.trusted" type="button" class="text-button" @click="revokeTrust">
          Revoke trust for {{ repository.name }}
        </button>
        <footer>
          <span class="muted">{{ gitVersion || 'Desktop runtime required' }}</span
          ><button class="primary">Save preferences</button>
        </footer>
      </form></AppModal
    >
    <AppModal v-if="modal === 'branch'" title="Branches" @close="modal = ''"
      ><form class="modal-form" @submit.prevent="branch">
        <label
          >Action<select v-model="branchAction">
            <option value="create">Create and switch</option>
            <option value="switch">Switch</option>
            <option value="track">Track a remote branch</option>
            <option value="rename">Rename</option>
            <option value="delete">Delete merged branch</option>
          </select></label
        ><label
          >{{ branchAction === 'create' ? 'New branch name' : 'Branch'
          }}<input
            v-if="branchAction === 'create'"
            v-model="branchName"
            required
            placeholder="feature/my-change"
          /><select v-else v-model="branchName" required>
            <option disabled value="">Choose a branch</option>
            <option
              v-for="b in branchAction === 'track' ? remoteBranches : localBranches"
              :key="b.name"
              :value="b.name"
            >
              {{ b.name }}
            </option>
          </select></label
        ><label v-if="branchAction === 'create'"
          >Start commit (blank uses HEAD)<input
            v-model="branchTarget"
            placeholder="Full commit hash" /></label
        ><label v-if="branchAction === 'rename' || branchAction === 'track'"
          >{{ branchAction === 'track' ? 'Local branch name' : 'New name'
          }}<input v-model="branchTarget" required /></label
        ><label v-if="branchAction === 'delete'" class="checkbox-label"
          ><input v-model="deleteConfirmed" type="checkbox" required /><span
            >Delete {{ branchName }}. Git will refuse if it contains unmerged work.</span
          ></label
        >
        <p class="muted">
          Local changes are preserved. Git may refuse to switch when changes would be overwritten.
        </p>
        <footer>
          <button type="button" class="subtle" @click="modal = ''">Cancel</button
          ><button
            class="primary"
            :disabled="!branchName || !canWrite || (branchAction === 'delete' && !deleteConfirmed)"
          >
            Apply
          </button>
        </footer>
      </form></AppModal
    >
    <AppModal
      v-if="modal === 'remote'"
      :title="remoteAction === 'pull' ? 'Pull · fast-forward only' : 'Remote operation'"
      @close="modal = ''"
      ><form class="modal-form" @submit.prevent="remote">
        <label
          >Action<select v-model="remoteAction">
            <option value="fetch">Fetch</option>
            <option value="pull">Pull · fast-forward only</option>
            <option value="push">Push</option>
            <option value="upstream">Set upstream</option>
          </select></label
        ><label
          >Remote<select v-model="chosenRemote" required>
            <option v-for="r in remotes" :key="r" :value="r">{{ r }}</option>
          </select></label
        ><label v-if="remoteAction === 'push' || remoteAction === 'upstream'"
          >{{ remoteAction === 'push' ? 'Local branch (blank uses Git default)' : 'Remote branch'
          }}<input
            v-model="remoteBranch"
            :required="remoteAction === 'upstream'"
            placeholder="main"
        /></label>
        <p v-if="!remotes.length" class="muted">
          No remotes configured. Add a remote using the terminal.
        </p>
        <p v-else class="muted">
          {{
            remoteAction === 'pull'
              ? 'Pull uses the current branch’s configured upstream and refuses divergent history.'
              : 'Uses your configured Git credentials. No force push or automatic stashing.'
          }}
        </p>
        <footer>
          <button type="button" class="subtle" @click="modal = ''">Cancel</button
          ><button class="primary" :disabled="!chosenRemote || !canWrite">Continue</button>
        </footer>
      </form></AppModal
    >
    <AppModal v-if="modal === 'identity'" title="Commit identity" @close="modal = ''"
      ><form class="modal-form" @submit.prevent="identity">
        <p class="muted">
          Set the author identity for this repository. Your global Git settings are unchanged.
        </p>
        <label>Name<input v-model="identityName" required autocomplete="name" /></label
        ><label
          >Email<input v-model="identityEmail" required type="email" autocomplete="email"
        /></label>
        <footer><button class="primary">Save repository identity</button></footer>
      </form></AppModal
    >
    <AppModal v-if="credentialPrompt" title="Git credentials" @close="answerCredential(null)"
      ><form class="modal-form" @submit.prevent="answerCredential(credentialValue)">
        <p>{{ credentialPrompt.text }}</p>
        <label
          >Response<input
            v-model="credentialValue"
            :type="/password|passphrase|token/i.test(credentialPrompt.text) ? 'password' : 'text'"
            autocomplete="off"
            required
            autofocus
        /></label>
        <p class="muted">
          Sent directly to Git for this operation. VijiGit does not save this response.
        </p>
        <footer>
          <button type="button" class="subtle" @click="answerCredential(null)">Cancel</button
          ><button class="primary">Continue</button>
        </footer>
      </form></AppModal
    >
    <ContextMenu
      v-if="contextMenu"
      v-bind="contextMenu"
      @close="contextMenu = undefined"
      @choose="chooseContextAction"
    />
  </div>
</template>
