import type { GitStatusSnapshot } from "../types/git";

export type ChangeGroup = "staged" | "unstaged" | "untracked";

export type ChangeFileRef = {
  path: string;
  label: string;
  group: ChangeGroup;
};

export type ChangeTreeNode = {
  name: string;
  path: string;
  kind: "dir" | "file";
  file?: ChangeFileRef;
  children?: ChangeTreeNode[];
};

export function flattenChangesForSection(
  st: GitStatusSnapshot,
  which: "staged" | "working",
): ChangeFileRef[] {
  if (which === "staged") {
    return st.staged.map((e) => ({
      path: e.path,
      label: e.label,
      group: "staged" as const,
    }));
  }
  const out: ChangeFileRef[] = [];
  for (const e of st.unstaged) {
    out.push({ path: e.path, label: e.label, group: "unstaged" });
  }
  for (const e of st.untracked) {
    out.push({ path: e.path, label: e.label, group: "untracked" });
  }
  return out;
}

function sortNodes(nodes: ChangeTreeNode[]) {
  nodes.sort((a, b) => {
    if (a.kind !== b.kind) return a.kind === "dir" ? -1 : 1;
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
  });
  for (const n of nodes) {
    if (n.children?.length) sortNodes(n.children);
  }
}

/** Build a directory tree from changed file paths (repo-relative, / or \\). */
export function buildChangeTree(files: ChangeFileRef[]): ChangeTreeNode[] {
  const root: ChangeTreeNode[] = [];

  for (const f of files) {
    const parts = f.path.replace(/\\/g, "/").split("/").filter(Boolean);
    if (parts.length === 0) continue;

    let siblings = root;
    let prefix = "";

    for (let depth = 0; depth < parts.length; depth++) {
      const name = parts[depth]!;
      prefix = prefix ? `${prefix}/${name}` : name;
      const isLeaf = depth === parts.length - 1;

      let idx = siblings.findIndex((n) => n.name === name);
      if (idx === -1) {
        const node: ChangeTreeNode = isLeaf
          ? { name, path: prefix, kind: "file", file: f }
          : { name, path: prefix, kind: "dir", children: [] };
        siblings.push(node);
        idx = siblings.length - 1;
      } else if (isLeaf) {
        const n = siblings[idx]!;
        n.kind = "file";
        n.file = f;
        delete n.children;
      }

      if (!isLeaf) {
        const n = siblings[idx]!;
        if (!n.children) n.children = [];
        siblings = n.children;
      }
    }
  }

  sortNodes(root);
  return root;
}

export type FlatChangeRow =
  | { type: "dir"; depth: number; name: string }
  | { type: "file"; depth: number; file: ChangeFileRef };

export function flattenChangeTree(nodes: ChangeTreeNode[], depth = 0): FlatChangeRow[] {
  const out: FlatChangeRow[] = [];
  for (const n of nodes) {
    if (n.kind === "dir") {
      out.push({ type: "dir", depth, name: n.name });
      if (n.children?.length) out.push(...flattenChangeTree(n.children, depth + 1));
    } else if (n.file) {
      out.push({ type: "file", depth, file: n.file });
    }
  }
  return out;
}
