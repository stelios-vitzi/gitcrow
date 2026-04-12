import { invoke } from "@tauri-apps/api/core";
import { computed, ref } from "vue";
import type {
  BranchInfo,
  FilePreview,
  GitStatusSnapshot,
  GraphCommit,
  RepoSummary,
  TreeNode,
} from "../types/git";

export type CenterMode = "preview" | "diff" | "commit";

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
  } catch (e) {
    errorBanner.value = String(e);
  }
}

export async function syncAfterOpen() {
  await refresh();
  await loadRecentList();
}

export async function openRepository(path: string) {
  errorBanner.value = "";
  await invoke<RepoSummary>("git_open_repo", { path });
  await syncAfterOpen();
}

export async function cloneRepository(url: string, parentDir: string) {
  errorBanner.value = "";
  await invoke<RepoSummary>("git_clone_repo", { url, parentDir });
  await syncAfterOpen();
}

export async function closeRepository() {
  await invoke("git_close_repo");
  currentPath.value = null;
  summary.value = null;
  status.value = null;
  tree.value = [];
  graphCommits.value = [];
  branches.value = [];
  selectedPath.value = null;
  selectedCommitId.value = null;
  diffText.value = "";
  preview.value = null;
  commitPatchText.value = "";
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

export async function restoreSession() {
  await loadRecentList();
  await refresh();
}
