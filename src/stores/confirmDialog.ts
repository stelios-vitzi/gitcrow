import { ref } from "vue";

export type ConfirmDialogPayload = {
  open: boolean;
  title: string;
  message: string;
  danger: boolean;
};

export const confirmDialogState = ref<ConfirmDialogPayload>({
  open: false,
  title: "",
  message: "",
  danger: true,
});

let resolver: ((ok: boolean) => void) | null = null;

/** Modal confirm; resolves `true` if user confirms, `false` on cancel or backdrop. */
export function showConfirmDialog(opts: {
  message: string;
  title?: string;
  danger?: boolean;
}): Promise<boolean> {
  if (resolver) {
    resolver(false);
    resolver = null;
  }
  return new Promise((resolve) => {
    resolver = resolve;
    confirmDialogState.value = {
      open: true,
      title: opts.title ?? "",
      message: opts.message,
      danger: opts.danger !== false,
    };
  });
}

export function resolveConfirmDialog(ok: boolean) {
  confirmDialogState.value = {
    ...confirmDialogState.value,
    open: false,
  };
  if (resolver) {
    resolver(ok);
    resolver = null;
  }
}
