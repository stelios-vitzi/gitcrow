import { ref } from "vue";
import { loadUserProfile } from "./userProfile";

export type AppModalState =
  | { kind: "closed" }
  | { kind: "confirm"; title: string; message: string; danger: boolean }
  | { kind: "preferences" };

export const appModal = ref<AppModalState>({ kind: "closed" });

let confirmResolver: ((ok: boolean) => void) | null = null;

/** Modal confirm; resolves `true` if user confirms, `false` on cancel or backdrop. */
export function showConfirmDialog(opts: {
  message: string;
  title?: string;
  danger?: boolean;
}): Promise<boolean> {
  if (confirmResolver) {
    confirmResolver(false);
    confirmResolver = null;
  }
  if (appModal.value.kind === "preferences") {
    appModal.value = { kind: "closed" };
    void loadUserProfile();
  }
  return new Promise((resolve) => {
    confirmResolver = resolve;
    appModal.value = {
      kind: "confirm",
      title: opts.title ?? "",
      message: opts.message,
      danger: opts.danger !== false,
    };
  });
}

export function resolveConfirmDialog(ok: boolean) {
  if (appModal.value.kind !== "confirm") return;
  appModal.value = { kind: "closed" };
  if (confirmResolver) {
    confirmResolver(ok);
    confirmResolver = null;
  }
}

/** Opens preferences inside the same shell as `showConfirmDialog`. */
export function openPreferencesModal() {
  if (confirmResolver) {
    confirmResolver(false);
    confirmResolver = null;
  }
  if (appModal.value.kind === "confirm") {
    appModal.value = { kind: "closed" };
  }
  appModal.value = { kind: "preferences" };
}

/** Close preferences and refresh profile from disk (same as legacy cancel). */
export function dismissPreferencesModal() {
  if (appModal.value.kind !== "preferences") return;
  appModal.value = { kind: "closed" };
  void loadUserProfile();
}
