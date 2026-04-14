import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { computed, ref } from "vue";
import { refresh } from "./repoWorkspace";

export type RemoteOpKind = "fetch" | "pull" | "push";
export type PullRunOptions = {
  remote?: string | null;
  branch?: string | null;
  rebase?: boolean;
  autostash?: boolean;
};
export type PushRunOptions = {
  remote?: string | null;
  branch?: string | null;
  force?: boolean;
  tags?: boolean;
};

export type GitRemoteProgressPayload = {
  operation: string;
  line: string;
  percent?: number | null;
};

export type GitRemoteOutcome = {
  log: string;
};

export const remoteDialogOpen = ref(false);
export const remoteLogsOpen = ref(false);
export const remoteOpKind = ref<RemoteOpKind | null>(null);
export const remotePhase = ref<"running" | "success" | "error">("running");
export const remotePercent = ref<number | null>(null);
export const remoteLog = ref("");
export const remoteGitRunning = ref(false);
export const remoteLastRunUnix = ref<number | null>(null);

export const remoteLastLine = computed(() => {
  const lines = remoteLog.value
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);
  return lines.length ? lines[lines.length - 1]! : "";
});

let progressUnlisten: UnlistenFn | null = null;

export async function setupRemoteProgressListener(): Promise<void> {
  if (progressUnlisten) return;
  progressUnlisten = await listen<GitRemoteProgressPayload>("git-remote-progress", (ev) => {
    const p = ev.payload;
    // Do not gate on remotePhase: when Git buffers output until exit, events can arrive after
    // invoke() resolves but before the UI applies outcome.log.
    if (p.line) {
      remoteLog.value += `${p.line}\n`;
    }
    if (p.percent != null && p.percent >= 0 && p.percent <= 100) {
      remotePercent.value = p.percent;
    }
  });
}

export function closeRemoteDialog() {
  remoteDialogOpen.value = false;
  remoteOpKind.value = null;
  remotePhase.value = "running";
  remotePercent.value = null;
  remoteLog.value = "";
}

export function closeRemoteLogs() {
  remoteLogsOpen.value = false;
}

export async function runRemoteGitOp(
  kind: RemoteOpKind,
  options?: PullRunOptions | PushRunOptions,
): Promise<void> {
  if (remoteGitRunning.value) return;

  await setupRemoteProgressListener();

  remoteGitRunning.value = true;
  remoteOpKind.value = kind;
  remotePhase.value = "running";
  remotePercent.value = null;
  remoteLog.value = "";
  remoteLogsOpen.value = false;

  const cmd = kind === "fetch" ? "git_fetch" : kind === "pull" ? "git_pull" : "git_push";

  try {
    const outcome = await invoke<GitRemoteOutcome>(
      cmd,
      kind === "fetch" ? undefined : { options },
    );
    if (outcome.log?.trim()) {
      remoteLog.value = `${outcome.log.trim()}\n`;
    }
    remotePhase.value = "success";
    if (remotePercent.value === null) {
      remotePercent.value = 100;
    }
    await refresh();
  } catch (e) {
    remotePhase.value = "error";
    const msg = String(e);
    if (msg && !remoteLog.value.includes(msg.trim())) {
      remoteLog.value += msg.endsWith("\n") ? msg : `${msg}\n`;
    }
  } finally {
    remoteGitRunning.value = false;
    remoteLastRunUnix.value = Math.floor(Date.now() / 1000);
  }
}
