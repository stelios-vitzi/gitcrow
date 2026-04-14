<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { ChevronDown, ChevronRight, Cloud, GitBranch } from "lucide-vue-next";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { sanitizeBranchName } from "../../git/branchName";
import type { GkMenuItem } from "../../types/contextMenu";
import { leftPanelWorkspace } from "../../stores/shellUi";
import {
  addSubmodule,
  branches,
  checkoutLocalBranch,
  checkoutRemoteTrack,
  createRemoteBranch,
  createBranchAt,
  createStash,
  createTag,
  deleteLocalTag,
  deleteRemoteTag,
  deleteRemoteBranch,
  deleteLocalBranch,
  errorBanner,
  graphCommits,
  hasLocalChanges,
  renameLocalBranch,
  cleanupMergedLocalBranches,
  stashApply,
  stashDrop,
  stashPop,
  stashShowPatch,
  stashes,
  status,
  submodules,
  tags,
  pruneRemote,
} from "../../stores/repoWorkspace";
import {
  closeRemoteLogs,
  remoteGitRunning,
  remoteLastLine,
  remoteLog,
  remoteLogsOpen,
  remoteOpKind,
  remotePercent,
  remotePhase,
  runRemoteGitOp,
} from "../../stores/remoteSync";
import GkContextMenu from "./GkContextMenu.vue";
import GkCodeBlock from "./GkCodeBlock.vue";

const { t } = useI18n();

const busyCheckout = ref(false);

/** Single-click selection (double-click checks out). */
type BranchSel = { name: string; isRemote: boolean };
const selectedBranch = ref<BranchSel | null>(null);

function isBranchSelected(name: string, isRemote: boolean): boolean {
  const s = selectedBranch.value;
  return s !== null && s.name === name && s.isRemote === isRemote;
}

function selectBranch(name: string, isRemote: boolean) {
  selectedBranch.value = { name, isRemote };
}

watch(
  branches,
  (list) => {
    if (selectedBranch.value !== null) return;
    const head = list.find((b) => !b.is_remote && b.is_head);
    if (head) {
      selectedBranch.value = { name: head.name, isRemote: false };
    }
  },
  { immediate: true },
);

const ctxOpen = ref(false);
const ctxX = ref(0);
const ctxY = ref(0);
const ctxBranchName = ref<string | null>(null);
const ctxIsRemote = ref(false);
const ctxIsHead = ref(false);
const ctxStashName = ref<string | null>(null);
const ctxTagName = ref<string | null>(null);
const ctxSection = ref<"local" | "remote" | "tags" | "stashes" | "submodules" | null>(null);

const localBranchesOpen = ref<boolean | null>(null);
const remoteBranchesOpen = ref<boolean | null>(null);
const tagsOpen = ref<boolean | null>(null);
const stashesOpen = ref<boolean | null>(null);
const submodulesOpen = ref<boolean | null>(null);

const localBranches = computed(() => branches.value.filter((b) => !b.is_remote));
const remoteBranches = computed(() =>
  branches.value.filter((b) => b.is_remote && !/^[^/]+\/HEAD$/i.test(b.name)),
);

function sectionIsOpen(state: boolean | null, hasContent: boolean): boolean {
  return state == null ? hasContent : state;
}

const remoteOpLabel = computed(() => {
  if (remoteOpKind.value === "fetch") return t("gk.fetch");
  if (remoteOpKind.value === "pull") return t("gk.pull");
  if (remoteOpKind.value === "push") return t("gk.push");
  return "—";
});

const remoteProgress = computed(() => {
  if (remoteGitRunning.value && remotePercent.value == null) return 10;
  return Math.min(100, Math.max(0, remotePercent.value ?? 0));
});

const remoteLatestLineLabel = computed(() => {
  if (remoteLastLine.value) return remoteLastLine.value;
  if (remotePhase.value === "success") return t("gk.remoteActivityNoChanges");
  return t("gk.remoteSyncNoOutput");
});

type GitCommandLogEntry = {
  command: string;
  userName: string;
  runAtMs: number;
};

const recentCmdLogsOpen = ref(false);
const recentCmdLogsLoading = ref(false);
const recentCmdLogs = ref<GitCommandLogEntry[]>([]);
const stashPatchOpen = ref(false);
const stashPatchTitle = ref("");
const stashPatchText = ref("");

function toStashConflictMessage(raw: unknown, op: "apply" | "pop"): string {
  const text = String(raw ?? "");
  const low = text.toLowerCase();
  if (
    low.includes("conflict") ||
    low.includes("unmerged") ||
    low.includes("could not restore untracked files") ||
    low.includes("would be overwritten by merge")
  ) {
    return op === "pop" ? t("ctx.stash.popConflict") : t("ctx.stash.applyConflict");
  }
  return text;
}

function formatLogDateTime(ms: number): string {
  try {
    return new Date(ms).toLocaleString();
  } catch {
    return "";
  }
}

async function openRecentCommandLogs() {
  if (recentCmdLogsLoading.value) return;
  recentCmdLogsLoading.value = true;
  errorBanner.value = "";
  try {
    recentCmdLogs.value = await invoke<GitCommandLogEntry[]>("git_command_log_last_3_days", { limit: 300 });
    recentCmdLogsOpen.value = true;
  } catch (e) {
    errorBanner.value = String(e);
  } finally {
    recentCmdLogsLoading.value = false;
  }
}

async function checkoutBranch(name: string, isRemote: boolean) {
  if (busyCheckout.value) return;
  busyCheckout.value = true;
  errorBanner.value = "";
  try {
    if (isRemote) {
      await checkoutRemoteTrack(name);
    } else {
      const local = localBranches.value.find((b) => b.name === name);
      if (local?.is_head) return;
      await checkoutLocalBranch(name);
    }
    const br = status.value?.branch;
    if (br) {
      selectedBranch.value = { name: br, isRemote: false };
    }
  } catch (e) {
    errorBanner.value = String(e);
  } finally {
    busyCheckout.value = false;
  }
}

function onBranchDoubleClick(name: string, isRemote: boolean) {
  void checkoutBranch(name, isRemote);
}

function openBranchContext(
  ev: MouseEvent,
  name: string,
  isRemote: boolean,
  isHead: boolean,
) {
  ctxStashName.value = null;
  ctxTagName.value = null;
  ctxSection.value = null;
  ctxBranchName.value = name;
  ctxIsRemote.value = isRemote;
  ctxIsHead.value = isHead;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

function openStashContext(ev: MouseEvent, stashName: string) {
  ctxSection.value = null;
  ctxBranchName.value = null;
  ctxTagName.value = null;
  ctxStashName.value = stashName;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

function openTagContext(ev: MouseEvent, tagName: string) {
  ctxSection.value = null;
  ctxBranchName.value = null;
  ctxStashName.value = null;
  ctxTagName.value = tagName;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

function openSectionContext(
  ev: MouseEvent,
  section: "local" | "remote" | "tags" | "stashes" | "submodules",
) {
  ctxSection.value = section;
  ctxBranchName.value = null;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

const ctxItems = computed((): GkMenuItem[] => {
  if (ctxSection.value) {
    if (ctxSection.value === "local") {
      return [
        { id: "section-create-branch", label: t("ctx.section.createBranch") },
        { id: "section-cleanup-merged-local", label: t("ctx.section.cleanupMergedLocalBranches") },
        { id: "section-copy-local", label: t("ctx.section.copyNames") },
      ];
    }
    if (ctxSection.value === "remote") {
      return [
        { id: "section-fetch", label: t("ctx.section.fetch") },
        { id: "section-create-remote-branch", label: t("ctx.section.createRemoteBranch") },
        { id: "section-prune-remote", label: t("ctx.section.pruneRemoteBranches") },
        { id: "section-copy-remote", label: t("ctx.section.copyNames") },
      ];
    }
    if (ctxSection.value === "tags") {
      return [
        { id: "section-create-tag", label: t("ctx.section.createTag") },
        { id: "section-copy-tags", label: t("ctx.section.copyNames") },
      ];
    }
    if (ctxSection.value === "stashes") {
      return [
        { id: "section-create-stash", label: t("ctx.section.createStash") },
        { id: "section-copy-stashes", label: t("ctx.section.copyNames") },
      ];
    }
    return [
      { id: "section-add-submodule", label: t("ctx.section.addSubmodule") },
      { id: "section-copy-submodules", label: t("ctx.section.copyNames") },
    ];
  }
  if (ctxStashName.value) {
    return [
      { id: "stash-apply", label: t("ctx.stash.apply") },
      { id: "stash-pop", label: t("ctx.stash.pop") },
      { id: "stash-show", label: t("ctx.stash.showPatch") },
      { id: "stash-drop", label: t("ctx.stash.drop"), danger: true },
      { id: "stash-copy", label: t("ctx.branch.copyName") },
    ];
  }
  if (ctxTagName.value) {
    return [
      { id: "tag-delete-local", label: t("ctx.tag.deleteLocal"), danger: true },
      { id: "tag-delete-remote", label: t("ctx.tag.deleteRemote"), danger: true },
      { id: "tag-copy", label: t("ctx.branch.copyName") },
    ];
  }
  const name = ctxBranchName.value;
  if (!name) return [];
  if (ctxIsRemote.value) {
    return [
      { id: "checkout", label: t("ctx.branch.checkoutTrack") },
      { id: "delete-remote", label: t("ctx.branch.deleteRemote"), danger: true },
      { id: "copy", label: t("ctx.branch.copyName") },
    ];
  }
  return [
    {
      id: "checkout",
      label: t("ctx.branch.checkout"),
      disabled: ctxIsHead.value || busyCheckout.value,
    },
    { id: "rename", label: t("ctx.branch.rename"), disabled: ctxIsHead.value },
    {
      id: "delete",
      label: t("ctx.branch.delete"),
      disabled: ctxIsHead.value,
      danger: true,
    },
    { id: "copy", label: t("ctx.branch.copyName") },
  ];
});

async function onCtxSelect(id: string) {
  if (ctxStashName.value) {
    const stashName = ctxStashName.value;
    errorBanner.value = "";
    try {
      if (id === "stash-apply") {
        await stashApply(stashName);
      } else if (id === "stash-pop") {
        await stashPop(stashName);
      } else if (id === "stash-show") {
        stashPatchTitle.value = stashName;
        stashPatchText.value = await stashShowPatch(stashName);
        stashPatchOpen.value = true;
      } else if (id === "stash-drop") {
        if (!window.confirm(t("ctx.stash.confirmDrop", { name: stashName }))) return;
        await stashDrop(stashName);
      } else if (id === "stash-copy") {
        await navigator.clipboard.writeText(stashName);
      }
    } catch (e) {
      if (id === "stash-apply" || id === "stash-pop") {
        errorBanner.value = toStashConflictMessage(e, id === "stash-pop" ? "pop" : "apply");
      } else {
        errorBanner.value = String(e);
      }
    }
    return;
  }
  if (ctxTagName.value) {
    const tagName = ctxTagName.value;
    errorBanner.value = "";
    try {
      if (id === "tag-delete-local") {
        if (!window.confirm(t("ctx.tag.confirmDeleteLocal", { name: tagName }))) return;
        await deleteLocalTag(tagName);
      } else if (id === "tag-delete-remote") {
        const remote = window.prompt(t("ctx.section.remoteNamePrompt"), "origin");
        if (remote === null || !remote.trim()) return;
        if (!window.confirm(t("ctx.tag.confirmDeleteRemote", { name: tagName, remote: remote.trim() }))) return;
        await deleteRemoteTag(remote.trim(), tagName);
      } else if (id === "tag-copy") {
        await navigator.clipboard.writeText(tagName);
      }
    } catch (e) {
      errorBanner.value = String(e);
    }
    return;
  }
  if (ctxSection.value) {
    errorBanner.value = "";
    try {
      if (id === "section-create-branch") {
        const name = window.prompt(t("ctx.branchNamePrompt"), "");
        if (name === null) return;
        const oid = graphCommits.value.find((c) => c.is_head)?.id ?? graphCommits.value[0]?.id;
        if (!oid) return;
        await createBranchAt(name, oid, true);
      } else if (id === "section-cleanup-merged-local") {
        if (!window.confirm(t("ctx.section.confirmCleanupMergedLocalBranches"))) return;
        const removed = await cleanupMergedLocalBranches();
        if (removed.length > 0) {
          errorBanner.value = t("ctx.section.cleanupMergedLocalBranchesDone", { count: removed.length });
        }
      } else if (id === "section-fetch") {
        await runRemoteGitOp("fetch");
      } else if (id === "section-create-remote-branch") {
        const remote = window.prompt(t("ctx.section.remoteNamePrompt"), "origin");
        if (remote === null) return;
        const local = status.value?.branch?.trim() || "";
        const localBranch =
          window.prompt(t("ctx.section.localBranchPrompt"), local) ?? "";
        if (!localBranch.trim()) return;
        const remoteBranch =
          window.prompt(t("ctx.section.remoteBranchPrompt"), localBranch) ?? "";
        if (!remoteBranch.trim()) return;
        await createRemoteBranch(remote, localBranch, remoteBranch);
      } else if (id === "section-prune-remote") {
        const remote = window.prompt(t("ctx.section.remoteNamePrompt"), "origin");
        if (remote === null) return;
        await pruneRemote(remote.trim() || undefined);
      } else if (id === "section-create-tag") {
        const name = window.prompt(t("ctx.section.tagNamePrompt"), "");
        if (name === null) return;
        await createTag(name);
      } else if (id === "section-create-stash") {
        const msg = window.prompt(t("ctx.section.stashMessagePrompt"), "") ?? "";
        await createStash(msg);
      } else if (id === "section-add-submodule") {
        const url = window.prompt(t("ctx.section.submoduleUrlPrompt"), "");
        if (url === null) return;
        const path = window.prompt(t("ctx.section.submodulePathPrompt"), "");
        if (path === null) return;
        await addSubmodule(url, path);
      } else if (id === "section-copy-local") {
        await navigator.clipboard.writeText(localBranches.value.map((b) => b.name).join("\n"));
      } else if (id === "section-copy-remote") {
        await navigator.clipboard.writeText(remoteBranches.value.map((b) => b.name).join("\n"));
      } else if (id === "section-copy-tags") {
        await navigator.clipboard.writeText(tags.value.join("\n"));
      } else if (id === "section-copy-stashes") {
        await navigator.clipboard.writeText(stashes.value.join("\n"));
      } else if (id === "section-copy-submodules") {
        await navigator.clipboard.writeText(submodules.value.join("\n"));
      }
    } catch (e) {
      errorBanner.value = String(e);
    }
    return;
  }
  const name = ctxBranchName.value;
  if (!name) return;
  errorBanner.value = "";
  try {
    if (id === "checkout") {
      await checkoutBranch(name, ctxIsRemote.value);
    } else if (id === "delete-remote" && ctxIsRemote.value) {
      if (!window.confirm(t("ctx.branch.confirmDeleteRemote", { name }))) return;
      await deleteRemoteBranch(name);
    } else if (id === "copy") {
      await navigator.clipboard.writeText(name);
    } else if (id === "rename" && !ctxIsRemote.value) {
      const next = window.prompt(t("ctx.branchRenamePrompt"), name);
      if (next === null) return;
      const clean = sanitizeBranchName(next);
      if (!clean || clean === name) return;
      await renameLocalBranch(name, next);
    } else if (id === "delete" && !ctxIsRemote.value) {
      if (!window.confirm(t("ctx.branch.confirmDelete", { name }))) return;
      await deleteLocalBranch(name);
    }
  } catch (e) {
    errorBanner.value = String(e);
  }
}
</script>

<template>
  <aside
    class="flex h-full min-h-0 w-[260px] shrink-0 flex-col border-r border-zinc-200 bg-zinc-100 dark:border-white/10 dark:bg-[#1e2229]"
  >
    <div
      class="shrink-0 border-b border-zinc-200 px-3 py-2 dark:border-white/10"
    >
      <p class="text-[10px] font-semibold uppercase tracking-wide text-neutral-500 dark:text-neutral-400">
        {{ t("gk.branchTab") }}
      </p>
    </div>

    <div
      class="shrink-0 border-b border-zinc-200 px-2 py-2 dark:border-white/10"
      role="tablist"
      :aria-label="t('gk.workspaceModeToggle')"
    >
      <div class="flex gap-0.5 rounded-lg border border-zinc-300/90 p-0.5 dark:border-white/15">
        <button
          type="button"
          role="tab"
          class="min-w-0 flex-1 rounded-md px-1.5 py-1.5 text-[10px] font-semibold leading-tight transition-colors"
          :class="
            leftPanelWorkspace === 'localChanges'
              ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
              : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
          "
          :aria-selected="leftPanelWorkspace === 'localChanges'"
          @click="leftPanelWorkspace = 'localChanges'"
        >
          <span class="inline-flex items-center gap-1">
            <span>{{ t("gk.workspaceLocalChanges") }}</span>
            <span
              v-if="hasLocalChanges"
              class="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-400/80 dark:bg-neutral-500/70"
              aria-hidden="true"
            />
          </span>
        </button>
        <button
          type="button"
          role="tab"
          class="min-w-0 flex-1 rounded-md px-1.5 py-1.5 text-[10px] font-semibold leading-tight transition-colors"
          :class="
            leftPanelWorkspace === 'commitGraph'
              ? 'bg-white text-zinc-900 shadow-sm dark:bg-white/15 dark:text-white'
              : 'text-neutral-600 hover:bg-white/50 dark:text-neutral-400 dark:hover:bg-white/5'
          "
          :aria-selected="leftPanelWorkspace === 'commitGraph'"
          @click="leftPanelWorkspace = 'commitGraph'"
        >
          {{ t("gk.workspaceCommitGraph") }}
        </button>
      </div>
    </div>

    <div class="min-h-0 flex-1 overflow-y-auto px-2 py-3 text-[11px]">
      <details
        class="group"
        :open="sectionIsOpen(localBranchesOpen, localBranches.length > 0)"
        @toggle="localBranchesOpen = ($event.currentTarget as HTMLDetailsElement).open"
      >
        <summary
          class="mb-1 flex cursor-pointer list-none items-center gap-1 rounded px-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500 hover:bg-zinc-200/70 dark:hover:bg-white/5"
          @contextmenu.prevent.stop="openSectionContext($event, 'local')"
        >
          <ChevronDown
            v-if="sectionIsOpen(localBranchesOpen, localBranches.length > 0)"
            class="h-3 w-3 shrink-0"
          />
          <ChevronRight v-else class="h-3 w-3 shrink-0" />
          <span>{{ t("gk.localBranches") }}</span>
          <span class="ml-auto text-[9px] normal-case opacity-80">({{ localBranches.length }})</span>
        </summary>
        <ul class="space-y-0.5">
          <li v-for="b in localBranches" :key="'l-' + b.name">
            <button
              type="button"
              class="flex w-full select-none items-center gap-1.5 rounded-md px-1.5 py-1 text-left transition-colors"
              :disabled="busyCheckout"
              :class="[
                b.is_head
                  ? 'bg-emerald-500/15 font-medium text-emerald-800 dark:text-emerald-200'
                  : 'text-zinc-800 hover:bg-zinc-200/80 dark:text-neutral-200 dark:hover:bg-white/5',
                isBranchSelected(b.name, false)
                  ? 'ring-1 ring-inset ring-violet-400/70 ring-offset-0 dark:ring-violet-400/50'
                  : '',
              ]"
              :aria-selected="isBranchSelected(b.name, false)"
              @click="selectBranch(b.name, false)"
              @dblclick="onBranchDoubleClick(b.name, false)"
              @contextmenu.prevent.stop="openBranchContext($event, b.name, false, b.is_head)"
            >
              <GitBranch
                class="h-3.5 w-3.5 shrink-0 opacity-90"
                :class="b.is_head ? 'text-emerald-600 dark:text-emerald-400' : 'text-violet-500/90 dark:text-violet-400/90'"
                aria-hidden="true"
              />
              <span class="min-w-0 flex-1 truncate">{{ b.name }}</span>
              <span v-if="b.is_head" class="shrink-0 text-[9px] text-emerald-600 dark:text-emerald-400">{{
                t("gk.currentBranch")
              }}</span>
            </button>
          </li>
          <li v-if="!localBranches.length" class="px-2 py-2 text-neutral-500">
            {{ t("gk.noBranches") }}
          </li>
        </ul>
      </details>

      <details
        class="group mt-3"
        :open="sectionIsOpen(remoteBranchesOpen, remoteBranches.length > 0)"
        @toggle="remoteBranchesOpen = ($event.currentTarget as HTMLDetailsElement).open"
      >
        <summary
          class="mb-1 flex cursor-pointer list-none items-center gap-1 rounded px-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500 hover:bg-zinc-200/70 dark:hover:bg-white/5"
          @contextmenu.prevent.stop="openSectionContext($event, 'remote')"
        >
          <ChevronDown
            v-if="sectionIsOpen(remoteBranchesOpen, remoteBranches.length > 0)"
            class="h-3 w-3 shrink-0"
          />
          <ChevronRight v-else class="h-3 w-3 shrink-0" />
          <span>{{ t("gk.remoteBranches") }}</span>
          <span class="ml-auto text-[9px] normal-case opacity-80">({{ remoteBranches.length }})</span>
        </summary>
        <ul class="space-y-0.5">
          <li v-for="b in remoteBranches" :key="'r-' + b.name">
            <button
              type="button"
              class="flex w-full select-none items-center gap-1.5 truncate rounded-md px-1.5 py-1 text-left text-neutral-500 hover:bg-white/5"
              :disabled="busyCheckout"
              :class="
                isBranchSelected(b.name, true)
                  ? 'ring-1 ring-inset ring-violet-400/70 ring-offset-0 dark:text-neutral-200 dark:ring-violet-400/50'
                  : ''
              "
              :title="t('ctx.branch.checkoutTrack')"
              :aria-selected="isBranchSelected(b.name, true)"
              @click="selectBranch(b.name, true)"
              @dblclick="onBranchDoubleClick(b.name, true)"
              @contextmenu.prevent.stop="openBranchContext($event, b.name, true, false)"
            >
              <Cloud class="h-3.5 w-3.5 shrink-0 text-sky-500/70 dark:text-sky-400/70" aria-hidden="true" />
              <span class="min-w-0 truncate">{{ b.name }}</span>
            </button>
          </li>
          <li v-if="!remoteBranches.length" class="px-2 py-2 text-neutral-600">
            {{ t("gk.noRemoteBranches") }}
          </li>
        </ul>
      </details>

      <details
        class="group mt-3"
        :open="sectionIsOpen(tagsOpen, tags.length > 0)"
        @toggle="tagsOpen = ($event.currentTarget as HTMLDetailsElement).open"
      >
        <summary
          class="mb-1 flex cursor-pointer list-none items-center gap-1 rounded px-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500 hover:bg-zinc-200/70 dark:hover:bg-white/5"
          @contextmenu.prevent.stop="openSectionContext($event, 'tags')"
        >
          <ChevronDown v-if="sectionIsOpen(tagsOpen, tags.length > 0)" class="h-3 w-3 shrink-0" />
          <ChevronRight v-else class="h-3 w-3 shrink-0" />
          <span>{{ t("gk.tags") }}</span>
          <span class="ml-auto text-[9px] normal-case opacity-80">({{ tags.length }})</span>
        </summary>
        <ul class="space-y-0.5">
          <li v-for="tg in tags" :key="'t-' + tg">
            <button
              type="button"
              class="w-full rounded px-2 py-1 text-left text-neutral-700 hover:bg-zinc-200/80 dark:text-neutral-300 dark:hover:bg-white/5"
              @contextmenu.prevent.stop="openTagContext($event, tg)"
            >
              {{ tg }}
            </button>
          </li>
          <li v-if="!tags.length" class="px-2 py-2 text-neutral-500">{{ t("git.sectionEmpty") }}</li>
        </ul>
      </details>

      <details
        class="group mt-3"
        :open="sectionIsOpen(stashesOpen, stashes.length > 0)"
        @toggle="stashesOpen = ($event.currentTarget as HTMLDetailsElement).open"
      >
        <summary
          class="mb-1 flex cursor-pointer list-none items-center gap-1 rounded px-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500 hover:bg-zinc-200/70 dark:hover:bg-white/5"
          @contextmenu.prevent.stop="openSectionContext($event, 'stashes')"
        >
          <ChevronDown v-if="sectionIsOpen(stashesOpen, stashes.length > 0)" class="h-3 w-3 shrink-0" />
          <ChevronRight v-else class="h-3 w-3 shrink-0" />
          <span>{{ t("gk.stashes") }}</span>
          <span class="ml-auto text-[9px] normal-case opacity-80">({{ stashes.length }})</span>
        </summary>
        <ul class="space-y-0.5">
          <li v-for="s in stashes" :key="'s-' + s">
            <button
              type="button"
              class="w-full rounded px-2 py-1 text-left text-neutral-700 hover:bg-zinc-200/80 dark:text-neutral-300 dark:hover:bg-white/5"
              @contextmenu.prevent.stop="openStashContext($event, s)"
            >
              {{ s }}
            </button>
          </li>
          <li v-if="!stashes.length" class="px-2 py-2 text-neutral-500">{{ t("git.sectionEmpty") }}</li>
        </ul>
      </details>

      <details
        class="group mt-3"
        :open="sectionIsOpen(submodulesOpen, submodules.length > 0)"
        @toggle="submodulesOpen = ($event.currentTarget as HTMLDetailsElement).open"
      >
        <summary
          class="mb-1 flex cursor-pointer list-none items-center gap-1 rounded px-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500 hover:bg-zinc-200/70 dark:hover:bg-white/5"
          @contextmenu.prevent.stop="openSectionContext($event, 'submodules')"
        >
          <ChevronDown
            v-if="sectionIsOpen(submodulesOpen, submodules.length > 0)"
            class="h-3 w-3 shrink-0"
          />
          <ChevronRight v-else class="h-3 w-3 shrink-0" />
          <span>{{ t("gk.submodules") }}</span>
          <span class="ml-auto text-[9px] normal-case opacity-80">({{ submodules.length }})</span>
        </summary>
        <ul class="space-y-0.5">
          <li v-for="sm in submodules" :key="'sm-' + sm" class="rounded px-2 py-1 text-neutral-700 dark:text-neutral-300">
            {{ sm }}
          </li>
          <li v-if="!submodules.length" class="px-2 py-2 text-neutral-500">{{ t("git.sectionEmpty") }}</li>
        </ul>
      </details>
    </div>
    <div class="shrink-0 border-t border-zinc-200 px-2 py-2 dark:border-white/10">
      <p class="mb-1 text-[9px] font-semibold uppercase tracking-wider text-neutral-500">
        {{ t("gk.remoteActivity") }}
      </p>
      <div class="rounded-md border border-zinc-300/80 bg-white/70 p-2 dark:border-white/10 dark:bg-black/20">
        <p class="truncate text-[10px] font-semibold text-zinc-700 dark:text-neutral-300">
          {{ t("gk.remoteCommandLabel", { op: remoteOpLabel }) }}
          <span
            class="ml-1"
            :class="
              remotePhase === 'error'
                ? 'text-red-500'
                : remoteGitRunning
                  ? 'text-amber-500'
                  : remotePhase === 'success'
                    ? 'text-emerald-500'
                    : 'text-neutral-500'
            "
            >({{
              remoteGitRunning
                ? t("gk.remoteActivityRunning")
                : remotePhase === 'success'
                  ? t("gk.remoteActivityDone")
                  : remotePhase === 'error'
                    ? t("gk.remoteActivityFailed")
                    : t("git.sectionEmpty")
            }})</span
          >
        </p>
        <div class="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-zinc-200 dark:bg-white/10">
          <div
            class="h-full rounded-full bg-emerald-500 transition-[width] duration-150 ease-out"
            :style="{ width: `${remoteProgress}%` }"
          />
        </div>
        <p class="mt-1 truncate text-[10px] text-neutral-600 dark:text-neutral-400">
          {{ remoteLatestLineLabel }}
        </p>
        <div class="mt-1 flex items-center justify-between gap-2">
          <button
            type="button"
            class="rounded px-1.5 py-0.5 text-[10px] font-medium text-zinc-600 hover:bg-zinc-100 disabled:opacity-50 dark:text-neutral-300 dark:hover:bg-white/10"
            :disabled="recentCmdLogsLoading"
            @click="openRecentCommandLogs"
          >
            {{ t("gk.remoteShowRecents") }}
          </button>
          <button
            type="button"
            class="rounded px-1.5 py-0.5 text-[10px] font-medium text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
            :disabled="!remoteLog.trim()"
            @click="remoteLogsOpen = true"
          >
            {{ t("gk.remoteShowAllLogs") }}
          </button>
        </div>
      </div>
    </div>

    <div
      v-if="remoteLogsOpen"
      class="fixed bottom-3 left-[270px] z-[220] w-[min(560px,calc(100vw-290px))] rounded-lg border border-zinc-200 bg-white shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
    >
      <div class="flex items-center justify-between border-b border-zinc-200 px-3 py-2 dark:border-white/10">
        <p class="text-xs font-semibold text-zinc-800 dark:text-neutral-100">
          {{ t("gk.remoteSyncTitle", { op: remoteOpLabel }) }}
        </p>
        <button
          type="button"
          class="rounded px-2 py-1 text-[11px] text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
          @click="closeRemoteLogs"
        >
          {{ t("windowPrefs.close") }}
        </button>
      </div>
      <pre class="max-h-60 overflow-auto p-3 font-mono text-[11px] leading-relaxed text-zinc-800 dark:text-neutral-200">{{
        remoteLog || t("gk.remoteSyncNoOutput")
      }}</pre>
    </div>

    <div
      v-if="recentCmdLogsOpen"
      class="fixed bottom-3 left-[270px] z-[221] w-[min(420px,calc(100vw-290px))] rounded-lg border border-zinc-200 bg-white shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
    >
      <div class="flex items-center justify-between border-b border-zinc-200 px-3 py-2 dark:border-white/10">
        <p class="text-xs font-semibold text-zinc-800 dark:text-neutral-100">
          {{ t("gk.remoteRecentCommandsTitle") }}
        </p>
        <button
          type="button"
          class="rounded px-2 py-1 text-[11px] text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
          @click="recentCmdLogsOpen = false"
        >
          {{ t("windowPrefs.close") }}
        </button>
      </div>
      <div class="max-h-72 overflow-auto p-2">
        <p v-if="recentCmdLogsLoading" class="px-1 py-2 text-[11px] text-neutral-500">
          {{ t("gk.remoteRecentCommandsLoading") }}
        </p>
        <p v-else-if="!recentCmdLogs.length" class="px-1 py-2 text-[11px] text-neutral-500">
          {{ t("gk.remoteRecentCommandsEmpty") }}
        </p>
        <div v-else class="space-y-1.5">
          <div
            v-for="(entry, idx) in recentCmdLogs"
            :key="`${entry.runAtMs}-${entry.command}-${idx}`"
            class="rounded-md border border-zinc-200/90 bg-zinc-50/80 px-2 py-1.5 dark:border-white/10 dark:bg-black/20"
          >
            <p class="truncate font-mono text-[11px] text-zinc-800 dark:text-neutral-100">{{ entry.command }}</p>
            <p class="mt-0.5 text-[10px] text-neutral-600 dark:text-neutral-400">
              {{ formatLogDateTime(entry.runAtMs) }}
            </p>
            <p class="text-[10px] text-neutral-600 dark:text-neutral-400">
              {{ t("gk.remoteRecentByUser", { user: entry.userName }) }}
            </p>
          </div>
        </div>
      </div>
    </div>

    <div
      v-if="stashPatchOpen"
      class="fixed bottom-3 left-[270px] z-[222] w-[min(780px,calc(100vw-290px))] rounded-lg border border-zinc-200 bg-white shadow-xl dark:border-white/10 dark:bg-[#1e2229]"
    >
      <div class="flex items-center justify-between border-b border-zinc-200 px-3 py-2 dark:border-white/10">
        <p class="truncate text-xs font-semibold text-zinc-800 dark:text-neutral-100">
          {{ t("ctx.stash.showPatch") }} — {{ stashPatchTitle }}
        </p>
        <button
          type="button"
          class="rounded px-2 py-1 text-[11px] text-zinc-600 hover:bg-zinc-100 dark:text-neutral-300 dark:hover:bg-white/10"
          @click="stashPatchOpen = false"
        >
          {{ t("windowPrefs.close") }}
        </button>
      </div>
      <div class="max-h-72 overflow-auto p-3">
        <GkCodeBlock :text="stashPatchText || t('git.sectionEmpty')" language="diff" />
      </div>
    </div>

    <GkContextMenu
      :open="ctxOpen"
      :x="ctxX"
      :y="ctxY"
      :items="ctxItems"
      @close="
        ctxOpen = false;
        ctxSection = null;
        ctxStashName = null;
        ctxTagName = null;
      "
      @select="onCtxSelect"
    />
  </aside>
</template>
