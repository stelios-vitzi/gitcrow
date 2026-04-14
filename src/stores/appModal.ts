import { ref } from "vue";

export type AppModalState =
  | { kind: "closed" }
  | { kind: "confirm"; title: string; message: string; danger: boolean };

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
