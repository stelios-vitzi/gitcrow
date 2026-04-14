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
    const normalized = f.path.replace(/\\/g, "/");
    const isDirHint = normalized.endsWith("/");
    const parts = normalized.split("/").filter(Boolean);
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
          ? isDirHint
            ? { name, path: prefix, kind: "dir", children: [] }
            : { name, path: prefix, kind: "file", file: f }
          : { name, path: prefix, kind: "dir", children: [] };
        siblings.push(node);
        idx = siblings.length - 1;
      } else if (isLeaf && !isDirHint) {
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
  | { type: "dir"; depth: number; name: string; path: string }
  | { type: "file"; depth: number; file: ChangeFileRef };

/** Depth-first list of file paths as shown when dirs in `collapsedDirPaths` are folded (children hidden). */
export function collectVisibleFilePaths(nodes: ChangeTreeNode[], collapsedDirPaths: Set<string>): string[] {
  const out: string[] = [];
  for (const n of nodes) {
    if (n.kind === "file" && n.file) {
      out.push(n.file.path);
    } else if (n.kind === "dir" && n.children?.length && !collapsedDirPaths.has(n.path)) {
      out.push(...collectVisibleFilePaths(n.children, collapsedDirPaths));
    }
  }
  return out;
}

/** Flatten tree for display. Directories in `collapsedDirPaths` do not list their children. */
export function flattenChangeTree(
  nodes: ChangeTreeNode[],
  collapsedDirPaths: Set<string>,
  depth = 0,
): FlatChangeRow[] {
  const out: FlatChangeRow[] = [];
  for (const n of nodes) {
    if (n.kind === "dir") {
      out.push({ type: "dir", depth, name: n.name, path: n.path });
      if (!collapsedDirPaths.has(n.path) && n.children?.length) {
        out.push(...flattenChangeTree(n.children, collapsedDirPaths, depth + 1));
      }
    } else if (n.file) {
      out.push({ type: "file", depth, file: n.file });
    }
  }
  return out;
}

function normPath(p: string): string {
  return p.replace(/\\/g, "/");
}

/** Find a directory node by its repo-relative path. */
export function findDirNode(nodes: ChangeTreeNode[], dirPath: string): ChangeTreeNode | null {
  const target = normPath(dirPath);
  for (const n of nodes) {
    if (n.kind === "dir" && normPath(n.path) === target) {
      return n;
    }
    if (n.kind === "dir" && n.children?.length) {
      const inner = findDirNode(n.children, dirPath);
      if (inner) return inner;
    }
  }
  return null;
}

/** All changed files under a directory (recursive), with group from the change list. */
export function collectDescendantFileRefs(roots: ChangeTreeNode[], dirPath: string): ChangeFileRef[] {
  const dir = findDirNode(roots, dirPath);
  if (!dir || dir.kind !== "dir" || !dir.children?.length) {
    return [];
  }
  const out: ChangeFileRef[] = [];
  function walk(n: ChangeTreeNode) {
    if (n.kind === "file" && n.file) {
      out.push(n.file);
    }
    if (n.children?.length) {
      for (const c of n.children) {
        walk(c);
      }
    }
  }
  for (const c of dir.children) {
    walk(c);
  }
  return out;
}
