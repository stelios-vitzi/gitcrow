import { invoke } from "@tauri-apps/api/core";
import { computed, ref } from "vue";
import { clearChangesSelection } from "./changesSelection";
import type {
  BranchInfo,
  FilePreview,
  GitStatusSnapshot,
  GraphCommit,
  RepoSummary,
  RepoTab,
  TreeNode,
} from "../types/git";

export type CenterMode = "preview" | "diff" | "commit";

export const tabs = ref<RepoTab[]>([]);
export const activeTabId = ref<string | null>(null);

export const currentPath = ref<string | null>(null);
export const summary = ref<RepoSummary | null>(null);
export const status = ref<GitStatusSnapshot | null>(null);
export const tree = ref<TreeNode[]>([]);
export const graphCommits = ref<GraphCommit[]>([]);
export const branches = ref<BranchInfo[]>([]);
export const recentRepos = ref<string[]>([]);

export const selectedPath = ref<string | null>(null);
export const selectedCommitId = ref<string | null>(null);
export const centerMode = ref<CenterMode>("preview");
export const diffStaged = ref(false);
export const diffText = ref("");
export const preview = ref<FilePreview | null>(null);
export const commitPatchText = ref("");
export const errorBanner = ref("");

export const isRepoOpen = computed(() => currentPath.value !== null);

export const activeTab = computed(() => tabs.value.find((t) => t.id === activeTabId.value) ?? null);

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

function resetWorkspaceView() {
  selectedPath.value = null;
  selectedCommitId.value = null;
  centerMode.value = "preview";
  diffStaged.value = false;
  diffText.value = "";
  preview.value = null;
  commitPatchText.value = "";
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
    clearChangesSelection();
    return;
  }
  try {
    const [st, tr, gc, br] = await Promise.all([
      invoke<GitStatusSnapshot>("git_status"),
      invoke<TreeNode[]>("git_tree"),
      invoke<GraphCommit[]>("git_commit_graph", { limit: 150 }),
      invoke<BranchInfo[]>("git_list_branches"),
    ]);
    status.value = st;
    tree.value = tr;
    graphCommits.value = gc;
    branches.value = br;
    summary.value = { path: p, branch: st.branch };
    clearChangesSelection();
  } catch (e) {
    errorBanner.value = String(e);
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
}

export async function closeTab(tabId: string) {
  const idx = tabs.value.findIndex((t) => t.id === tabId);
  if (idx === -1) return;
  tabs.value = tabs.value.filter((t) => t.id !== tabId);
  if (tabs.value.length === 0) {
    await invoke("git_close_repo");
    activeTabId.value = null;
    currentPath.value = null;
    summary.value = null;
    status.value = null;
    tree.value = [];
    graphCommits.value = [];
    branches.value = [];
    resetWorkspaceView();
    return;
  }
  const nextIdx = idx >= tabs.value.length ? tabs.value.length - 1 : idx;
  const next = tabs.value[nextIdx]!;
  activeTabId.value = next.id;
  resetWorkspaceView();
  await invoke<RepoSummary>("git_open_repo", { path: next.path });
  await syncAfterOpen();
}

/** Close the active repository tab (GitKraken-style). */
export async function closeCurrentTab() {
  if (!activeTabId.value) return;
  await closeTab(activeTabId.value);
}

export async function restoreSession() {
  await loadRecentList();
  await refresh();
  const p = currentPath.value;
  if (!p) {
    tabs.value = [];
    activeTabId.value = null;
    return;
  }
  const normalized = normalizeRepoPath(p);
  const match = tabs.value.find((t) => pathsEqualRepo(t.path, normalized));
  if (match) {
    activeTabId.value = match.id;
    return;
  }
  const id = newTabId();
  tabs.value = [...tabs.value, { id, path: normalized }];
  activeTabId.value = id;
}

export async function selectFileForPreview(path: string) {
  selectedPath.value = path;
  selectedCommitId.value = null;
  centerMode.value = "preview";
  preview.value = await invoke<FilePreview>("git_preview_file", { path });
  diffText.value = "";
  commitPatchText.value = "";
}

export async function selectFileForDiff(path: string, staged: boolean) {
  selectedPath.value = path;
  selectedCommitId.value = null;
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
  commitPatchText.value = await invoke<string>("git_show_commit", { oid });
  preview.value = null;
  diffText.value = "";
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
  selectedCommitId.value = null;
  commitPatchText.value = "";
}

export async function submitCommit(subject: string, body: string) {
  await invoke<string>("git_commit", {
    subject,
    body: body.trim() ? body : null,
  });
  await refresh();
  diffText.value = "";
  preview.value = null;
  commitPatchText.value = "";
  selectedCommitId.value = null;
}
