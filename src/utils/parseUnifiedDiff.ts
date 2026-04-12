/** Line for display: file content only (no diff --git / @@ headers). */
export type DiffDisplayLine = {
  kind: "context" | "add" | "remove";
  text: string;
};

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

  for (const raw of patch.split(/\r?\n/)) {
    const line = raw;
    /* Trailing newline yields ""; real blank lines in unified diff use " " */
    if (line === "") {
      continue;
    }

    if (isPatchMetadataLine(line)) {
      continue;
    }

    if (line.startsWith("Binary files ") && line.includes(" differ")) {
      out.push({ kind: "context", text: line });
      continue;
    }

    if (line.startsWith("-")) {
      out.push({ kind: "remove", text: line.slice(1) });
      continue;
    }

    if (line.startsWith("+")) {
      out.push({ kind: "add", text: line.slice(1) });
      continue;
    }

    if (line.startsWith(" ") || line === "") {
      out.push({
        kind: "context",
        text: line.startsWith(" ") ? line.slice(1) : "",
      });
      continue;
    }

    out.push({ kind: "context", text: line });
  }

  return out;
}
