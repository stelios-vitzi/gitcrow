import { ref } from "vue";
import type { GitStatusSnapshot } from "../types/git";

/** Multi-select for staged paths (unstage in bulk). */
export const changesSelStaged = ref<Set<string>>(new Set());
/** Multi-select for working tree (unstaged + untracked; stage in bulk). */
export const changesSelWorking = ref<Set<string>>(new Set());

/** Anchor row index for Shift+click range (per list). */
export let anchorIndexStaged = 0;
export let anchorIndexWorking = 0;

export function clearChangesSelection() {
  changesSelStaged.value = new Set();
  changesSelWorking.value = new Set();
}

export function setAnchorStaged(i: number) {
  anchorIndexStaged = i;
}

export function setAnchorWorking(i: number) {
  anchorIndexWorking = i;
}

/** Unstaged first, then untracked — stable order for shift-range. */
export function workingTreeRows(st: GitStatusSnapshot | null) {
  if (!st) return [];
  const rows: { path: string; label: string; isUntracked: boolean }[] = [];
  for (const e of st.unstaged) {
    rows.push({ path: e.path, label: e.label, isUntracked: false });
  }
  for (const e of st.untracked) {
    rows.push({ path: e.path, label: e.label, isUntracked: true });
  }
  return rows;
}

export function workingTreePathList(st: GitStatusSnapshot | null): string[] {
  return workingTreeRows(st).map((r) => r.path);
}

export function stagedPathList(st: GitStatusSnapshot | null): string[] {
  return st?.staged.map((e) => e.path) ?? [];
}
