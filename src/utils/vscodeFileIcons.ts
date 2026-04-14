import { getIconForFile } from "vscode-icons-js";

const ICON_BASE_URL = "https://raw.githubusercontent.com/vscode-icons/vscode-icons/master/icons/";

export function resolveVsCodeFileIconUrl(path: string): string | null {
  const p = (path || "").trim();
  if (!p) return null;
  try {
    const iconName = getIconForFile(p);
    if (!iconName) return null;
    return `${ICON_BASE_URL}${iconName}`;
  } catch {
    return null;
  }
}

