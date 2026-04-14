/**
 * Normalize a branch name from user input: trim, turn spaces into hyphens, collapse repeats.
 */
export function sanitizeBranchName(raw: string): string {
  return raw
    .trim()
    .replace(/\s+/g, "-")
    .replace(/-{2,}/g, "-")
    .replace(/^-+/, "")
    .replace(/-+$/, "");
}
