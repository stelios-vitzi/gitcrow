import type { TreeNode } from "../types/git";

/** All file paths from a HEAD tree, sorted, for flat list view. */
export function flattenTreeFilePaths(nodes: TreeNode[]): { path: string; name: string }[] {
  const out: { path: string; name: string }[] = [];

  function walk(list: TreeNode[]) {
    for (const n of list) {
      if (n.kind === "file") {
        out.push({ path: n.path, name: n.name });
      } else if (n.children?.length) {
        walk(n.children);
      }
    }
  }

  walk(nodes);
  out.sort((a, b) => a.path.localeCompare(b.path, undefined, { sensitivity: "base" }));
  return out;
}
