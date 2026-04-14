import { invoke } from "@tauri-apps/api/core";
import { computed, ref } from "vue";
import { clearChangesSelection } from "./changesSelection";
import { sanitizeBranchName } from "../git/branchName";
import type {
  BranchInfo,
  CommitDetails,
  CommitIdentityPreview,
  FilePreview,
  GitStatusSnapshot,
  GitConflictState,
  GraphCommit,
  InstalledEditorInfo,
  LogEntry,
  RepoSummary,
  RepoTab,
  TreeNode,
} from "../types/git";

export type CenterMode = "preview" | "diff" | "commit";

export const tabs = ref<RepoTab[]>([]);
export const activeTabId = ref<string | null>(null);
/** Per-repo dirty cache keyed by normalized repo path (updated when that repo is active/refreshed). */
export const tabLocalChangesByPath = ref<Record<string, boolean>>({});

export const currentPath = ref<string | null>(null);
export const summary = ref<RepoSummary | null>(null);
export const status = ref<GitStatusSnapshot | null>(null);
export const tree = ref<TreeNode[]>([]);
export const graphCommits = ref<GraphCommit[]>([]);
export const branches = ref<BranchInfo[]>([]);
export const tags = ref<string[]>([]);
export const stashes = ref<string[]>([]);
export const submodules = ref<string[]>([]);
export const recentRepos = ref<string[]>([]);
/** Full OIDs of commits in `@{u}..HEAD` (local, not pushed). Empty if no upstream. */
export const unpushedCommitOids = ref<string[]>([]);

export const selectedPath = ref<string | null>(null);
export const selectedCommitId = ref<string | null>(null);
export const centerMode = ref<CenterMode>("preview");
export const diffStaged = ref(false);
export const diffText = ref("");
export const preview = ref<FilePreview | null>(null);
export const commitPatchText = ref("");
export const selectedCommitDetails = ref<CommitDetails | null>(null);
export const commitBrowseTree = ref<TreeNode[]>([]);
export const commitChangedPaths = ref<string[]>([]);
export const selectedCommitDiffPath = ref<string | null>(null);
export const commitFilePatchText = ref("");
export const commitTreePreviewPath = ref<string | null>(null);
export const commitTreePreviewText = ref("");
export const errorBanner = ref("");

/** Resolved author for the next commit (from prefs + `origin` + repo config). */
export const commitIdentityPreview = ref<CommitIdentityPreview | null>(null);
export const undoAvailable = ref(false);
export const redoAvailable = ref(false);
export const conflictState = ref<GitConflictState>({
  has_conflicts: false,
  in_progress_operation: null,
  conflicted_paths: [],
});
export const installedEditors = ref<InstalledEditorInfo[]>([]);

const WORKSPACE_SESSION_KEY = "workspace_session_v1";

type PersistedWorkspaceV1 = {
  v: 1;
  tabPaths: string[];
  activePath: string | null;
};

export const isRepoOpen = computed(() => currentPath.value !== null);

export const activeTab = computed(() => tabs.value.find((t) => t.id === activeTabId.value) ?? null);

function hasWorkingChanges(st: GitStatusSnapshot | null): boolean {
  if (!st) return false;
  return st.staged.length > 0 || st.unstaged.length > 0 || st.untracked.length > 0;
}

export const hasLocalChanges = computed(() => hasWorkingChanges(status.value));

export function tabHasLocalChanges(path: string): boolean {
  const normalized = normalizeRepoPath(path);
  if (currentPath.value && pathsEqualRepo(currentPath.value, normalized)) {
    return hasWorkingChanges(status.value);
  }
  return tabLocalChangesByPath.value[normalized] ?? false;
}

function newTabId(): string {
  return typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `tab-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
}

export function normalizeRepoPath(p: string): string {
  return p.trim().replace(/[/\\]+$/, "");
}

export function pathsEqualRepo(a: string, b: string): boolean {
  const na = normalizeRepoPath(a).replace(/\\/g, "/").toLowerCase();
  const nb = normalizeRepoPath(b).replace(/\\/g, "/").toLowerCase();
  return na === nb;
}

function uniqueRepoPathsPreserveOrder(paths: string[]): string[] {
  const out: string[] = [];
  for (const p of paths) {
    const n = normalizeRepoPath(p);
    if (!out.some((x) => pathsEqualRepo(x, n))) out.push(n);
  }
  return out;
}

function orderPathsForRestore(paths: string[], activePath: string | null): string[] {
  const uniq = uniqueRepoPathsPreserveOrder(paths);
  if (uniq.length === 0) return [];
  if (!activePath) return uniq;
  const na = normalizeRepoPath(activePath);
  const first = uniq.find((p) => pathsEqualRepo(p, na));
  if (!first) return uniq;
  const rest = uniq.filter((p) => !pathsEqualRepo(p, first));
  return [first, ...rest];
}

function parsePersistedWorkspace(raw: string | null): PersistedWorkspaceV1 | null {
  if (!raw) return null;
  try {
    const o = JSON.parse(raw) as unknown;
    if (!o || typeof o !== "object") return null;
    const rec = o as Record<string, unknown>;
    if (rec.v !== 1) return null;
    if (!Array.isArray(rec.tabPaths) || !rec.tabPaths.every((p) => typeof p === "string")) {
      return null;
    }
    const ap = rec.activePath;
    if (ap != null && typeof ap !== "string") return null;
    return {
      v: 1,
      tabPaths: rec.tabPaths as string[],
      activePath: ap == null ? null : ap,
    };
  } catch {
    return null;
  }
}

async function persistWorkspaceSession() {
  try {
    const tabPaths = tabs.value.map((t) => normalizeRepoPath(t.path));
    const active = activeTab.value;
    const activePath = active ? normalizeRepoPath(active.path) : null;
    const payload: PersistedWorkspaceV1 = {
      v: 1,
      tabPaths,
      activePath,
    };
    await invoke("set_app_meta", {
      key: WORKSPACE_SESSION_KEY,
      value: JSON.stringify(payload),
    });
  } catch {
    /* Web preview or storage unavailable */
  }
}

function clearCommitSelection() {
  selectedCommitId.value = null;
  commitPatchText.value = "";
  selectedCommitDetails.value = null;
  commitBrowseTree.value = [];
  commitChangedPaths.value = [];
  selectedCommitDiffPath.value = null;
  commitFilePatchText.value = "";
  commitTreePreviewPath.value = null;
  commitTreePreviewText.value = "";
}

function resetWorkspaceView() {
  selectedPath.value = null;
  centerMode.value = "preview";
  diffStaged.value = false;
  diffText.value = "";
  preview.value = null;
  clearCommitSelection();
  clearChangesSelection();
}

export async function loadRecentList() {
  try {
    recentRepos.value = await invoke<string[]>("git_recent_repos", { limit: 20 });
  } catch {
    recentRepos.value = [];
  }
}

export async function refresh() {
  errorBanner.value = "";
  const p = await invoke<string | null>("git_get_current_repo");
  currentPath.value = p;
  if (!p) {
    summary.value = null;
    status.value = null;
    tree.value = [];
    graphCommits.value = [];
    branches.value = [];
    tags.value = [];
    stashes.value = [];
    submodules.value = [];
    unpushedCommitOids.value = [];
    commitIdentityPreview.value = null;
    undoAvailable.value = false;
    redoAvailable.value = false;
    conflictState.value = {
      has_conflicts: false,
      in_progress_operation: null,
      conflicted_paths: [],
    };
    clearChangesSelection();
    tabLocalChangesByPath.value = {};
    return;
  }
  try {
    const [st, tr, gc, br, tg, sh, sm, unp, ident, undoState, conflict] = await Promise.all([
      invoke<GitStatusSnapshot>("git_status"),
      invoke<TreeNode[]>("git_tree"),
      invoke<GraphCommit[]>("git_commit_graph", { limit: 150 }),
      invoke<BranchInfo[]>("git_list_branches"),
      invoke<string[]>("git_list_tags"),
      invoke<string[]>("git_list_stashes"),
      invoke<string[]>("git_list_submodules"),
      invoke<string[]>("git_unpushed_commits"),
      invoke<CommitIdentityPreview>("git_resolve_commit_identity"),
      invoke<{ canUndo: boolean; canRedo: boolean }>("git_undo_redo_state"),
      invoke<GitConflictState>("git_conflict_state"),
    ]);
    status.value = st;
    tree.value = tr;
    graphCommits.value = gc;
    branches.value = br;
    tags.value = tg;
    stashes.value = sh;
    submodules.value = sm;
    unpushedCommitOids.value = unp;
    commitIdentityPreview.value = ident;
    undoAvailable.value = !!undoState?.canUndo;
    redoAvailable.value = !!undoState?.canRedo;
    conflictState.value = conflict ?? {
      has_conflicts: false,
      in_progress_operation: null,
      conflicted_paths: [],
    };
    summary.value = { path: p, branch: st.branch };
    tabLocalChangesByPath.value = {
      ...tabLocalChangesByPath.value,
      [normalizeRepoPath(p)]: hasWorkingChanges(st),
    };
    clearChangesSelection();
  } catch (e) {
    errorBanner.value = String(e);
    commitIdentityPreview.value = null;
  }
}

export async function loadInstalledEditors() {
  try {
    installedEditors.value = await invoke<InstalledEditorInfo[]>("list_installed_editors");
  } catch {
    installedEditors.value = [];
  }
}

export async function openPathInEditor(path: string, editorId: string) {
  await invoke("open_in_editor", { path, editorId });
}

/** Reload author preview only (e.g. after saving identity in preferences). */
export async function loadCommitIdentityPreview() {
  if (!currentPath.value) {
    commitIdentityPreview.value = null;
    return;
  }
  try {
    commitIdentityPreview.value = await invoke<CommitIdentityPreview>("git_resolve_commit_identity");
  } catch {
    commitIdentityPreview.value = null;
  }
}

export async function syncAfterOpen() {
  await refresh();
  await loadRecentList();
}

export async function switchToTab(tabId: string) {
  const tab = tabs.value.find((t) => t.id === tabId);
  if (!tab) return;
  activeTabId.value = tabId;
  errorBanner.value = "";
  resetWorkspaceView();
  await invoke<RepoSummary>("git_open_repo", { path: tab.path });
  await syncAfterOpen();
  await persistWorkspaceSession();
}

export async function openRepository(path: string) {
  const normalized = normalizeRepoPath(path);
  errorBanner.value = "";
  const existing = tabs.value.find((t) => pathsEqualRepo(t.path, normalized));
  if (existing) {
    await switchToTab(existing.id);
    return;
  }
  await invoke<RepoSummary>("git_open_repo", { path: normalized });
  const id = newTabId();
  tabs.value = [...tabs.value, { id, path: normalized }];
  activeTabId.value = id;
  resetWorkspaceView();
  await syncAfterOpen();
  await persistWorkspaceSession();
}

export async function cloneRepository(url: string, parentDir: string) {
  errorBanner.value = "";
  const sum = await invoke<RepoSummary>("git_clone_repo", {
    url,
    parentDir: parentDir.trim(),
  });
  const normalized = normalizeRepoPath(sum.path);
  const existing = tabs.value.find((t) => pathsEqualRepo(t.path, normalized));
  if (existing) {
    await switchToTab(existing.id);
    await syncAfterOpen();
    return;
  }
  const id = newTabId();
  tabs.value = [...tabs.value, { id, path: normalized }];
  activeTabId.value = id;
  resetWorkspaceView();
  await syncAfterOpen();
  await persistWorkspaceSession();
}

export async function closeTab(tabId: string) {
  const idx = tabs.value.findIndex((t) => t.id === tabId);
  if (idx === -1) return;
  const closing = tabs.value[idx];
  tabs.value = tabs.value.filter((t) => t.id !== tabId);
  if (closing) {
    const key = normalizeRepoPath(closing.path);
    const next = { ...tabLocalChangesByPath.value };
    delete next[key];
    tabLocalChangesByPath.value = next;
  }
  if (tabs.value.length === 0) {
    await invoke("git_close_repo");
    activeTabId.value = null;
    currentPath.value = null;
    summary.value = null;
    status.value = null;
    tree.value = [];
    graphCommits.value = [];
    branches.value = [];
    commitIdentityPreview.value = null;
    resetWorkspaceView();
    await persistWorkspaceSession();
    return;
  }
  const nextIdx = idx >= tabs.value.length ? tabs.value.length - 1 : idx;
  const next = tabs.value[nextIdx]!;
  activeTabId.value = next.id;
  resetWorkspaceView();
  await invoke<RepoSummary>("git_open_repo", { path: next.path });
  await syncAfterOpen();
  await persistWorkspaceSession();
}

/** Close the active repository tab (GitKraken-style). */
export async function closeCurrentTab() {
  if (!activeTabId.value) return;
  await closeTab(activeTabId.value);
}

export async function openGitBashForCurrentRepo() {
  errorBanner.value = "";
  await invoke("open_git_bash_current_repo");
}

/** Open Explorer/Finder at a tracked file/folder path (relative to current repo). */
export async function showPathInFileManager(path: string) {
  errorBanner.value = "";
  await invoke("open_in_file_manager", { path });
}

export async function restoreSession() {
  await loadRecentList();

  let raw: string | null = null;
  try {
    raw = await invoke<string | null>("get_app_meta", { key: WORKSPACE_SESSION_KEY });
  } catch {
    raw = null;
  }

  const parsed = parsePersistedWorkspace(raw);
  if (!parsed || parsed.tabPaths.length === 0) {
    tabs.value = [];
    activeTabId.value = null;
    await refresh();
    return;
  }

  const ordered = orderPathsForRestore(parsed.tabPaths, parsed.activePath);
  let openedPath: string | null = null;
  for (const path of ordered) {
    try {
      await invoke<RepoSummary>("git_open_repo", { path });
      openedPath = path;
      break;
    } catch {
      continue;
    }
  }

  if (!openedPath) {
    tabs.value = [];
    activeTabId.value = null;
    try {
      await invoke("git_close_repo");
    } catch {
      /* noop */
    }
    await persistWorkspaceSession();
    await refresh();
    return;
  }

  const allPaths = uniqueRepoPathsPreserveOrder(parsed.tabPaths);
  tabs.value = allPaths.map((p) => ({ id: newTabId(), path: p }));
  const active = tabs.value.find((t) => pathsEqualRepo(t.path, openedPath));
  activeTabId.value = active?.id ?? tabs.value[0]!.id;

  await syncAfterOpen();
  await persistWorkspaceSession();
}

export async function selectFileForPreview(path: string) {
  selectedPath.value = path;
  clearCommitSelection();
  centerMode.value = "preview";
  preview.value = await invoke<FilePreview>("git_preview_file", { path });
  diffText.value = "";
  commitPatchText.value = "";
}

export async function selectFileForDiff(path: string, staged: boolean) {
  selectedPath.value = path;
  clearCommitSelection();
  centerMode.value = "diff";
  diffStaged.value = staged;
  diffText.value = await invoke<string>("git_diff", { path, staged });
  preview.value = null;
  commitPatchText.value = "";
}

export async function selectCommitView(oid: string) {
  selectedCommitId.value = oid;
  selectedPath.value = null;
  centerMode.value = "commit";
  preview.value = null;
  diffText.value = "";
  commitTreePreviewPath.value = null;
  commitTreePreviewText.value = "";
  const [patch, details, paths, treeAt] = await Promise.all([
    invoke<string>("git_show_commit", { oid }),
    invoke<CommitDetails>("git_commit_details", { oid }),
    invoke<string[]>("git_commit_changed_paths", { oid }),
    invoke<TreeNode[]>("git_commit_tree_at", { oid }),
  ]);
  commitPatchText.value = patch;
  selectedCommitDetails.value = details;
  commitChangedPaths.value = paths;
  commitBrowseTree.value = treeAt;
  selectedCommitDiffPath.value = paths[0] ?? null;
  commitFilePatchText.value = selectedCommitDiffPath.value
    ? await invoke<string>("git_commit_file_patch", {
        oid,
        path: selectedCommitDiffPath.value,
      })
    : "";
}

export async function selectCommitDiffFile(path: string) {
  const oid = selectedCommitId.value;
  if (!oid) return;
  selectedCommitDiffPath.value = path;
  commitFilePatchText.value = await invoke<string>("git_commit_file_patch", { oid, path });
}

export async function selectCommitTreeFile(path: string) {
  const oid = selectedCommitId.value;
  if (!oid) return;
  commitTreePreviewPath.value = path;
  try {
    commitTreePreviewText.value = await invoke<string>("git_read_file_at_commit", { oid, path });
  } catch (e) {
    commitTreePreviewText.value = String(e);
  }
}

export async function stagePaths(paths: string[]) {
  if (paths.length === 0) return;
  await invoke("git_stage", { paths });
  await refresh();
  if (selectedPath.value) {
    try {
      await selectFileForDiff(selectedPath.value, true);
    } catch {
      await selectFileForPreview(selectedPath.value);
    }
  }
}

export async function unstagePaths(paths: string[]) {
  if (paths.length === 0) return;
  await invoke("git_unstage", { paths });
  await refresh();
  if (selectedPath.value) {
    try {
      await selectFileForDiff(selectedPath.value, false);
    } catch {
      await selectFileForPreview(selectedPath.value);
    }
  }
}

export async function checkoutLocalBranch(name: string) {
  errorBanner.value = "";
  await invoke("git_checkout_local_branch", { name });
  await refresh();
  clearCommitSelection();
}

export async function checkoutDetached(oid: string) {
  errorBanner.value = "";
  await invoke("git_checkout_detached", { oid });
  await refresh();
  clearCommitSelection();
}

export async function createBranchAt(name: string, oid: string, checkout: boolean) {
  const clean = sanitizeBranchName(name);
  if (!clean) {
    errorBanner.value = "";
    return;
  }
  errorBanner.value = "";
  await invoke("git_create_branch_at", { name: clean, oid, checkout });
  await refresh();
  if (checkout) {
    clearCommitSelection();
  }
}

export async function createTag(name: string) {
  const clean = name.trim();
  if (!clean) return;
  errorBanner.value = "";
  await invoke("git_create_tag", { name: clean });
  await refresh();
}

export async function createStash(message: string) {
  errorBanner.value = "";
  await invoke("git_create_stash", { message });
  await refresh();
}

export async function stashApply(stashRef: string) {
  errorBanner.value = "";
  await invoke("git_stash_apply", { stashRef });
  await refresh();
}

export async function stashPop(stashRef: string) {
  errorBanner.value = "";
  await invoke("git_stash_pop", { stashRef });
  await refresh();
}

export async function stashDrop(stashRef: string) {
  errorBanner.value = "";
  await invoke("git_stash_drop", { stashRef });
  await refresh();
}

export async function stashShowPatch(stashRef: string): Promise<string> {
  return invoke<string>("git_stash_show_patch", { stashRef });
}

export async function addSubmodule(url: string, path: string) {
  const u = url.trim();
  const p = path.trim();
  if (!u || !p) return;
  errorBanner.value = "";
  await invoke("git_add_submodule", { url: u, path: p });
  await refresh();
}

export async function deleteLocalBranch(name: string) {
  errorBanner.value = "";
  await invoke("git_delete_local_branch", { name });
  await refresh();
}

export async function renameLocalBranch(oldName: string, newName: string) {
  const clean = sanitizeBranchName(newName);
  if (!clean) {
    errorBanner.value = "";
    return;
  }
  errorBanner.value = "";
  await invoke("git_rename_local_branch", { oldName, newName: clean });
  await refresh();
}

export async function checkoutRemoteTrack(remoteBranchName: string) {
  errorBanner.value = "";
  await invoke("git_checkout_remote_track", { remoteBranchName });
  await refresh();
  clearCommitSelection();
}

export async function createRemoteBranch(remote: string, localBranch: string, remoteBranch: string) {
  errorBanner.value = "";
  await invoke("git_create_remote_branch", { remote, localBranch, remoteBranch });
  await refresh();
}

export async function deleteRemoteBranch(remoteBranchName: string) {
  errorBanner.value = "";
  await invoke("git_delete_remote_branch", { remoteBranchName });
  await refresh();
}

export async function pruneRemote(remote?: string) {
  errorBanner.value = "";
  await invoke("git_prune_remote", { remote: remote?.trim() ? remote.trim() : null });
  await refresh();
}

export async function deleteLocalTag(name: string) {
  errorBanner.value = "";
  await invoke("git_delete_local_tag", { name });
  await refresh();
}

export async function deleteRemoteTag(remote: string, tag: string) {
  errorBanner.value = "";
  await invoke("git_delete_remote_tag", { remote, tag });
  await refresh();
}

export async function cleanupMergedLocalBranches(): Promise<string[]> {
  errorBanner.value = "";
  const removed = await invoke<string[]>("git_cleanup_merged_local_branches");
  await refresh();
  return removed;
}

export async function gitignoreExists(): Promise<boolean> {
  return invoke<boolean>("git_gitignore_exists");
}

export async function createGitignore() {
  errorBanner.value = "";
  await invoke("git_create_gitignore");
  await refresh();
}

export async function ignorePath(path: string, isDir: boolean) {
  errorBanner.value = "";
  await invoke("git_ignore_path", { path, isDir });
  await refresh();
}

export async function mergeCommit(oid: string) {
  errorBanner.value = "";
  await invoke("git_merge_commit", { oid });
  await refresh();
  clearCommitSelection();
}

export async function cherryPickCommit(oid: string) {
  errorBanner.value = "";
  await invoke("git_cherry_pick", { oid });
  await refresh();
  clearCommitSelection();
}

export async function rebaseOnto(ontoOid: string) {
  errorBanner.value = "";
  await invoke("git_rebase_onto", { ontoOid });
  await refresh();
}

export async function rebaseContinue() {
  errorBanner.value = "";
  await invoke("git_rebase_continue");
  await refresh();
}

export async function rebaseAbort() {
  errorBanner.value = "";
  await invoke("git_rebase_abort");
  await refresh();
}

export async function cherryPickContinue() {
  errorBanner.value = "";
  await invoke("git_cherry_pick_continue");
  await refresh();
}

export async function cherryPickAbort() {
  errorBanner.value = "";
  await invoke("git_cherry_pick_abort");
  await refresh();
}

export async function mergeAbort() {
  errorBanner.value = "";
  await invoke("git_merge_abort");
  await refresh();
}

export async function resetToCommit(oid: string, mode: "soft" | "mixed" | "hard") {
  errorBanner.value = "";
  await invoke("git_reset_to_commit", { oid, mode });
  await refresh();
  clearCommitSelection();
}

export async function revertCommit(oid: string) {
  errorBanner.value = "";
  await invoke("git_revert_commit", { oid });
  await refresh();
  clearCommitSelection();
}

export async function discardWorkdirPaths(paths: string[]) {
  if (paths.length === 0) return;
  errorBanner.value = "";
  await invoke("git_discard_workdir", { paths });
  await refresh();
  if (selectedPath.value && paths.includes(selectedPath.value)) {
    try {
      await selectFileForDiff(selectedPath.value, false);
    } catch {
      await selectFileForPreview(selectedPath.value);
    }
  }
}

export async function deleteUntrackedPath(path: string) {
  errorBanner.value = "";
  await invoke("git_delete_untracked_path", { path });
  await refresh();
  if (selectedPath.value === path) {
    selectedPath.value = null;
    preview.value = null;
    diffText.value = "";
  }
}

export async function submitCommit(subject: string, body: string) {
  await invoke<string>("git_commit", {
    subject,
    body: body.trim() ? body : null,
  });
  await refresh();
  diffText.value = "";
  preview.value = null;
  clearCommitSelection();
}

export async function undoLastGitAction() {
  errorBanner.value = "";
  await invoke("git_undo_last_action");
  await refresh();
}

export async function redoLastGitAction() {
  errorBanner.value = "";
  await invoke("git_redo_last_action");
  await refresh();
}

export async function fileHistory(path: string, limit = 30): Promise<LogEntry[]> {
  return invoke<LogEntry[]>("git_file_history", { path, limit });
}

