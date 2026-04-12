import { describe, expect, it } from "vitest";
import { parseUnifiedDiffForDisplay } from "./parseUnifiedDiff";

describe("parseUnifiedDiffForDisplay", () => {
  it("strips headers and colors hunks", () => {
    const patch = `diff --git a/foo.txt b/foo.txt
index 1234567..89abcde 100644
--- a/foo.txt
+++ b/foo.txt
@@ -1,3 +1,3 @@
 line1
-removed
+added
 line3
`;
    expect(parseUnifiedDiffForDisplay(patch)).toEqual([
      { kind: "context", text: "line1" },
      { kind: "remove", text: "removed" },
      { kind: "add", text: "added" },
      { kind: "context", text: "line3" },
    ]);
  });

  it("strips legacy git2 F/H line noise", () => {
    const patch = `Fdiff --git a/x b/x
H@@ -1 +1 @@
-a
+b
`;
    expect(parseUnifiedDiffForDisplay(patch)).toEqual([
      { kind: "remove", text: "a" },
      { kind: "add", text: "b" },
    ]);
  });

  it("keeps binary notice as context", () => {
    const patch = `Binary files a/bin and b/bin differ
`;
    expect(parseUnifiedDiffForDisplay(patch)).toEqual([
      { kind: "context", text: "Binary files a/bin and b/bin differ" },
    ]);
  });
});
