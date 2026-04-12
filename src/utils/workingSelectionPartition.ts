import type { GitStatusSnapshot } from "../types/git";

/** Split selected working-tree paths into unstaged vs untracked (paths not in either are ignored). */
export function partitionWorkingPaths(
  st: GitStatusSnapshot | null,
  paths: string[],
): { unstaged: string[]; untracked: string[] } {
  if (!st) return { unstaged: [], untracked: [] };
  const unstSet = new Set(st.unstaged.map((e) => e.path));
  const untSet = new Set(st.untracked.map((e) => e.path));
  const unstaged: string[] = [];
  const untracked: string[] = [];
  for (const p of paths) {
    if (unstSet.has(p)) unstaged.push(p);
    else if (untSet.has(p)) untracked.push(p);
  }
  return { unstaged, untracked };
}
