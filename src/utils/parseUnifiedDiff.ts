/** Line for display: file content only (no diff --git / @@ headers). */
export type DiffDisplayLine = {
  kind: "context" | "add" | "remove";
  text: string;
  oldLine: number | null;
  newLine: number | null;
};

/** Strip legacy git2 double-prefix if present (F/H + normal patch line). */
function stripGit2Noise(line: string): string {
  if (line.startsWith("F") && line.length > 1) {
    const r = line.slice(1);
    if (
      r.startsWith("diff --git ") ||
      r.startsWith("Binary files ") ||
      r.startsWith("similarity index ") ||
      r.startsWith("dissimilarity index ")
    ) {
      return r;
    }
  }
  if (line.startsWith("H") && line.length > 1 && line.slice(1).startsWith("@@")) {
    return line.slice(1);
  }
  return line;
}

function isPatchMetadataLine(line: string): boolean {
  if (line.startsWith("\\ No newline at end of file")) return true;
  if (line.startsWith("diff --git ")) return true;
  if (line.startsWith("index ")) return true;
  if (line.startsWith("--- ")) return true;
  if (line.startsWith("+++ ")) return true;
  if (line.startsWith("@@")) return true;
  if (line.startsWith("new file mode")) return true;
  if (line.startsWith("deleted file mode")) return true;
  if (line.startsWith("similarity index ")) return true;
  if (line.startsWith("dissimilarity index ")) return true;
  if (line.startsWith("rename from ")) return true;
  if (line.startsWith("rename to ")) return true;
  return false;
}

/**
 * Parses unified diff text into display lines: context (neutral), additions (green), removals (red).
 * Drops patch metadata (diff --git, index, ---/+++, hunk headers, etc.).
 */
export function parseUnifiedDiffForDisplay(patch: string): DiffDisplayLine[] {
  const out: DiffDisplayLine[] = [];
  if (!patch.trim()) return out;

  let oldLn = 0;
  let newLn = 0;
  let inHunk = false;

  function parseHunkHeader(line: string): { oldStart: number; newStart: number } | null {
    const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line.trim());
    if (!m) return null;
    return { oldStart: Number(m[1]), newStart: Number(m[2]) };
  }

  for (const raw of patch.split(/\r?\n/)) {
    const line = stripGit2Noise(raw);
    /* Trailing newline yields ""; real blank lines in unified diff use " " */
    if (line === "") {
      continue;
    }

    const h = parseHunkHeader(line);
    if (h) {
      oldLn = h.oldStart;
      newLn = h.newStart;
      inHunk = true;
      continue;
    }

    if (isPatchMetadataLine(line)) {
      continue;
    }

    if (line.startsWith("Binary files ") && line.includes(" differ")) {
      out.push({ kind: "context", text: line, oldLine: null, newLine: null });
      continue;
    }

    if (line.startsWith("-")) {
      const curOld = inHunk ? oldLn : 0;
      out.push({ kind: "remove", text: line.slice(1), oldLine: inHunk ? curOld : null, newLine: null });
      if (inHunk) oldLn += 1;
      continue;
    }

    if (line.startsWith("+")) {
      const curNew = inHunk ? newLn : 0;
      out.push({ kind: "add", text: line.slice(1), oldLine: null, newLine: inHunk ? curNew : null });
      if (inHunk) newLn += 1;
      continue;
    }

    if (line.startsWith(" ") || line === "") {
      const curOld = inHunk ? oldLn : 0;
      const curNew = inHunk ? newLn : 0;
      out.push({
        kind: "context",
        text: line.startsWith(" ") ? line.slice(1) : "",
        oldLine: inHunk ? curOld : null,
        newLine: inHunk ? curNew : null,
      });
      if (inHunk) {
        oldLn += 1;
        newLn += 1;
      }
      continue;
    }

    out.push({ kind: "context", text: line, oldLine: null, newLine: null });
  }

  return out;
}

export type DiffDisplayLineWithHunk = DiffDisplayLine & { hunkIndex: number };

/** Display lines with hunk index (0-based) for staging individual hunks. */
export function parseUnifiedDiffForDisplayWithHunks(patch: string): DiffDisplayLineWithHunk[] {
  const out: DiffDisplayLineWithHunk[] = [];
  if (!patch.trim()) return out;

  let hunkIndex = -1;
  let oldLn = 0;
  let newLn = 0;

  function parseHunkHeader(line: string): { oldStart: number; newStart: number } | null {
    const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line.trim());
    if (!m) return null;
    return { oldStart: Number(m[1]), newStart: Number(m[2]) };
  }

  for (const raw of patch.split(/\r?\n/)) {
    const line = stripGit2Noise(raw);
    if (line === "") {
      continue;
    }

    const h = parseHunkHeader(line);
    if (h) {
      hunkIndex += 1;
      oldLn = h.oldStart;
      newLn = h.newStart;
      continue;
    }

    if (isPatchMetadataLine(line)) {
      continue;
    }

    const hi = Math.max(0, hunkIndex);

    if (line.startsWith("Binary files ") && line.includes(" differ")) {
      out.push({ kind: "context", text: line, oldLine: null, newLine: null, hunkIndex: hi });
      continue;
    }

    if (line.startsWith("-")) {
      out.push({
        kind: "remove",
        text: line.slice(1),
        oldLine: oldLn || null,
        newLine: null,
        hunkIndex: hi,
      });
      oldLn += 1;
      continue;
    }

    if (line.startsWith("+")) {
      out.push({
        kind: "add",
        text: line.slice(1),
        oldLine: null,
        newLine: newLn || null,
        hunkIndex: hi,
      });
      newLn += 1;
      continue;
    }

    if (line.startsWith(" ") || line === "") {
      out.push({
        kind: "context",
        text: line.startsWith(" ") ? line.slice(1) : "",
        oldLine: oldLn || null,
        newLine: newLn || null,
        hunkIndex: hi,
      });
      oldLn += 1;
      newLn += 1;
      continue;
    }

    out.push({ kind: "context", text: line, oldLine: null, newLine: null, hunkIndex: hi });
  }

  return out;
}

function isHunkStartLine(line: string): boolean {
  const s = stripGit2Noise(line);
  return s.startsWith("@@") && s.length > 2;
}

/**
 * One apply fragment per hunk (preamble + single @@ block), suitable for `git apply --cached`.
 */
export function buildHunkApplyPatches(patch: string): string[] {
  const raw = patch.replace(/\r\n/g, "\n");
  const lines = raw.split("\n");
  const hunkStarts: number[] = [];
  lines.forEach((line, i) => {
    if (isHunkStartLine(line)) {
      hunkStarts.push(i);
    }
  });

  if (hunkStarts.length === 0) {
    const t = patch.trim();
    if (!t) return [];
    return [raw.endsWith("\n") ? raw : `${raw}\n`];
  }

  const preamble = lines.slice(0, hunkStarts[0]!).join("\n");
  const out: string[] = [];
  for (let i = 0; i < hunkStarts.length; i++) {
    const from = hunkStarts[i]!;
    const to = hunkStarts[i + 1] ?? lines.length;
    const chunk = lines.slice(from, to).join("\n");
    out.push(`${preamble}\n${chunk}\n`);
  }
  return out;
}

export function isBinaryDiffPatch(patch: string): boolean {
  return /Binary files .+ differ/.test(patch) && !patch.includes("\n@@");
}
