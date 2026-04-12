import { describe, expect, it } from "vitest";
import type { GitStatusSnapshot } from "../types/git";
import { buildChangeTree, flattenChangesForSection } from "./changePathsToTree";

describe("buildChangeTree", () => {
  it("groups paths by directory", () => {
    const st: GitStatusSnapshot = {
      branch: "main",
      staged: [],
      unstaged: [
        { path: "src/a.ts", label: "M" },
        { path: "src/b.ts", label: "M" },
      ],
      untracked: [{ path: "README.md", label: "?" }],
    };
    const files = flattenChangesForSection(st, "working");
    const tree = buildChangeTree(files);
    expect(tree.some((n) => n.name === "src" && n.kind === "dir")).toBe(true);
    expect(tree.some((n) => n.name === "README.md" && n.kind === "file")).toBe(true);
  });
});
