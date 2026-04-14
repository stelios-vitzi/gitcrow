export interface RepoSummary {
  path: string;
  branch: string;
}

/** Open repository tab (multi-project workspace). */
export interface RepoTab {
  id: string;
  path: string;
}

export interface FileEntry {
  path: string;
  label: string;
}

export interface GitStatusSnapshot {
  branch: string;
  staged: FileEntry[];
  unstaged: FileEntry[];
  untracked: FileEntry[];
  conflicts: FileEntry[];
}

export interface GitConflictState {
  has_conflicts: boolean;
  in_progress_operation: "merge" | "rebase" | "cherry-pick" | null;
  conflicted_paths: string[];
}

export interface InstalledEditorInfo {
  id: string;
  label: string;
  launchCommand: string;
}

export interface LogEntry {
  id: string;
  summary: string;
  body: string;
  author: string;
  time_unix: number;
}

/** Commit with parent edges for graph rendering (topological, newest first). */
export interface GraphCommit {
  id: string;
  parents: string[];
  summary: string;
  author: string;
  time_unix: number;
  /** Branch ref names (local or remote) pointing at this commit. */
  ref_names: string[];
  /** Current checked-out commit (`HEAD`). */
  is_head: boolean;
}

export interface CommitDetails {
  id: string;
  summary: string;
  body: string;
  author: string;
  authorEmail: string;
  timeUnix: number;
}

export interface BranchInfo {
  name: string;
  is_head: boolean;
  is_remote: boolean;
}

export interface TreeNode {
  name: string;
  path: string;
  kind: string;
  children?: TreeNode[];
}

export interface FilePreview {
  text: string;
  source: string;
}

/** How the next commit author line will be resolved (matches `origin` host to hosted accounts). */
export interface CommitIdentityPreview {
  name: string;
  email: string;
  source: string;
  originUrl: string | null;
  matchedAccountHost: string | null;
}
