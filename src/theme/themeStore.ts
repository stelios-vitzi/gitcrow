import { invoke } from "@tauri-apps/api/core";
import { computed, ref, watch } from "vue";

const THEME_KEY = "theme";

export type ThemePreference = "light" | "dark" | "system";

export function effectiveIsDark(
  preference: ThemePreference,
  prefersDark: boolean,
): boolean {
  if (preference === "dark") return true;
  if (preference === "light") return false;
  return prefersDark;
}

function parseStored(value: string | null | undefined): ThemePreference | null {
  if (value === "light" || value === "dark" || value === "system") return value;
  return null;
}

export const preference = ref<ThemePreference>("system");
const prefersDark = ref(false);
let media: MediaQueryList | null = null;
let initialized = false;

export const effectiveDark = computed(() =>
  effectiveIsDark(preference.value, prefersDark.value),
);

function syncMedia() {
  prefersDark.value = media?.matches ?? false;
}

function applyDom() {
  document.documentElement.classList.toggle("dark", effectiveDark.value);
}

watch([preference, prefersDark], applyDom, { immediate: true });

async function loadPreference() {
  try {
    const raw = await invoke<string | null>("get_app_meta", { key: THEME_KEY });
    const parsed = parseStored(raw);
    if (parsed) preference.value = parsed;
  } catch {
    /* Web preview */
  }
}

export async function setPreference(next: ThemePreference) {
  preference.value = next;
  try {
    await invoke("set_app_meta", { key: THEME_KEY, value: next });
  } catch {
    /* Offline preview */
  }
}

export function cycleTheme() {
  const order: ThemePreference[] = ["system", "light", "dark"];
  const i = order.indexOf(preference.value);
  const next = order[(i + 1) % order.length];
  void setPreference(next);
}

/** Call once from the app root (e.g. App.vue onMounted). */
export function initTheme() {
  if (initialized) return;
  initialized = true;
  media = window.matchMedia("(prefers-color-scheme: dark)");
  prefersDark.value = media.matches;
  media.addEventListener("change", syncMedia);
  void loadPreference();
}
