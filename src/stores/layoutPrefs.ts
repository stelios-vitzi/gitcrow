import { invoke } from "@tauri-apps/api/core";
import { reactive } from "vue";

const LAYOUT_PREFS_KEY = "layout_prefs_v1";

type LayoutPrefs = {
  leftPanelWidth: number;
  localInspectorWidth: number;
  localTopPanePct: number;
  localChangesViewMode: "list" | "tree";
  graphTopPanePct: number;
  commitInspectorListWidth: number;
  commitTreeListWidth: number;
  windowWidth: number | null;
  windowHeight: number | null;
};

const defaults: LayoutPrefs = {
  leftPanelWidth: 260,
  localInspectorWidth: 520,
  localTopPanePct: 50,
  localChangesViewMode: "list",
  graphTopPanePct: 54,
  commitInspectorListWidth: 260,
  commitTreeListWidth: 280,
  windowWidth: null,
  windowHeight: null,
};

export const layoutPrefs = reactive<LayoutPrefs>({ ...defaults });

let loaded = false;
let persistTimer: ReturnType<typeof setTimeout> | null = null;
let windowTrackBound = false;

function clamp(n: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, n));
}

function sanitize(raw: Partial<LayoutPrefs>): LayoutPrefs {
  const mode = raw.localChangesViewMode === "tree" ? "tree" : "list";
  return {
    leftPanelWidth: clamp(Number(raw.leftPanelWidth ?? defaults.leftPanelWidth), 220, 520),
    localInspectorWidth: clamp(Number(raw.localInspectorWidth ?? defaults.localInspectorWidth), 320, 900),
    localTopPanePct: clamp(Number(raw.localTopPanePct ?? defaults.localTopPanePct), 25, 75),
    localChangesViewMode: mode,
    graphTopPanePct: clamp(Number(raw.graphTopPanePct ?? defaults.graphTopPanePct), 30, 80),
    commitInspectorListWidth: clamp(
      Number(raw.commitInspectorListWidth ?? defaults.commitInspectorListWidth),
      200,
      520,
    ),
    commitTreeListWidth: clamp(Number(raw.commitTreeListWidth ?? defaults.commitTreeListWidth), 220, 560),
    windowWidth:
      raw.windowWidth == null ? null : clamp(Number(raw.windowWidth), 900, 4096),
    windowHeight:
      raw.windowHeight == null ? null : clamp(Number(raw.windowHeight), 600, 2160),
  };
}

async function persistNow() {
  try {
    await invoke("set_app_meta", { key: LAYOUT_PREFS_KEY, value: JSON.stringify(layoutPrefs) });
  } catch {
    /* noop: web preview or unavailable storage */
  }
}

export async function flushLayoutPrefs() {
  if (persistTimer) {
    clearTimeout(persistTimer);
    persistTimer = null;
  }
  await persistNow();
}

function schedulePersist() {
  if (persistTimer) {
    clearTimeout(persistTimer);
  }
  persistTimer = setTimeout(() => {
    persistTimer = null;
    void persistNow();
  }, 160);
}

export function setLayoutPref<K extends keyof LayoutPrefs>(key: K, value: LayoutPrefs[K]) {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  (layoutPrefs as any)[key] = value;
  schedulePersist();
}

export async function loadLayoutPrefs() {
  if (loaded) return;
  loaded = true;
  try {
    const raw = await invoke<string | null>("get_app_meta", { key: LAYOUT_PREFS_KEY });
    if (!raw) return;
    const parsed = JSON.parse(raw) as Partial<LayoutPrefs>;
    Object.assign(layoutPrefs, sanitize(parsed));
  } catch {
    /* noop */
  }
}

export async function applySavedWindowSize() {
  const w = layoutPrefs.windowWidth;
  const h = layoutPrefs.windowHeight;
  if (!w || !h) return;
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const { LogicalSize } = await import("@tauri-apps/api/dpi");
    const win = getCurrentWindow();
    // In dev, initial set can be ignored until the native window is fully ready.
    const apply = async () => {
      await win.setSize(new LogicalSize(w, h));
    };
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    await apply();
    setTimeout(() => {
      void apply();
    }, 180);
    setTimeout(() => {
      void apply();
    }, 520);
  } catch {
    /* noop in browser/dev preview */
  }
}

export function startWindowSizeTracking() {
  if (windowTrackBound) return;
  windowTrackBound = true;
  const updateFromDom = () => {
    setLayoutPref("windowWidth", Math.round(window.innerWidth));
    setLayoutPref("windowHeight", Math.round(window.innerHeight));
  };
  updateFromDom();
  window.addEventListener("resize", updateFromDom);
  window.addEventListener("beforeunload", () => {
    void flushLayoutPrefs();
  });

  void (async () => {
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const win = getCurrentWindow();
      const size = await win.innerSize();
      setLayoutPref("windowWidth", Math.round(size.width));
      setLayoutPref("windowHeight", Math.round(size.height));
      await win.onResized(async () => {
        const sz = await win.innerSize();
        setLayoutPref("windowWidth", Math.round(sz.width));
        setLayoutPref("windowHeight", Math.round(sz.height));
      });
      await win.onCloseRequested(() => {
        void flushLayoutPrefs();
      });
    } catch {
      /* browser/dev preview fallback already active */
    }
  })();
}
