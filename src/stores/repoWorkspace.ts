import { invoke } from "@tauri-apps/api/core";
import { computed, ref } from "vue";
import type {
  FilePreview,
  GitStatusSnapshot,
  LogEntry,
  RepoSummary,
  TreeNode,
} from "../types/git";

export const currentPath = ref<string | null>(null);
export const summary = ref<RepoSummary | null>(null);
export const status = ref<GitStatusSnapshot | null>(null);
export const tree = ref<TreeNode[]>([]);
export const history = ref<LogEntry[]>([]);
export const recentRepos = ref<string[]>([]);

export const selectedPath = ref<string | null>(null);
export const centerMode = ref<"diff" | "preview">("preview");
export const diffStaged = ref(false);
export const diffText = ref("");
export const preview = ref<FilePreview | null>(null);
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
    history.value = [];
    return;
  }
  try {
    const [st, tr, lg] = await Promise.all([
      invoke<GitStatusSnapshot>("git_status"),
      invoke<TreeNode[]>("git_tree"),
      invoke<LogEntry[]>("git_log", { limit: 80 }),
    ]);
    status.value = st;
    tree.value = tr;
    history.value = lg;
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
  history.value = [];
  selectedPath.value = null;
  diffText.value = "";
  preview.value = null;
}

export async function selectFileForPreview(path: string) {
  selectedPath.value = path;
  centerMode.value = "preview";
  preview.value = await invoke<FilePreview>("git_preview_file", { path });
  diffText.value = "";
}

export async function selectFileForDiff(path: string, staged: boolean) {
  selectedPath.value = path;
  centerMode.value = "diff";
  diffStaged.value = staged;
  diffText.value = await invoke<string>("git_diff", { path, staged });
  preview.value = null;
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

export async function submitCommit(subject: string, body: string) {
  await invoke<string>("git_commit", {
    subject,
    body: body.trim() ? body : null,
  });
  await refresh();
  diffText.value = "";
  preview.value = null;
}

export async function restoreSession() {
  await loadRecentList();
  await refresh();
}
