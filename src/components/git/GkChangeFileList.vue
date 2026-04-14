<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { GkMenuItem } from "../../types/contextMenu";
import {
  anchorIndexStaged,
  anchorIndexWorking,
  changesSelStaged,
  changesSelWorking,
  setAnchorStaged,
  setAnchorWorking,
  stagedPathList,
  workingTreePathList,
  workingTreeRows as buildWorkingRows,
} from "../../stores/changesSelection";
import { showConfirmDialog } from "../../stores/appModal";
import {
  deleteUntrackedPath,
  discardWorkdirPaths,
  errorBanner,
  selectFileForDiff,
  selectFileForPreview,
  selectedPath,
  showPathInFileManager,
  stagePaths,
  status,
  ignorePath,
  unstagePaths,
} from "../../stores/repoWorkspace";
import { partitionWorkingPaths } from "../../utils/workingSelectionPartition";
import GkFileTypeIcon from "./GkFileTypeIcon.vue";
import GkContextMenu from "./GkContextMenu.vue";

const props = withDefaults(
  defineProps<{
    variant: "staged" | "working";
    /** Tighter padding in bottom staging bar */
    density?: "bar" | "panel";
  }>(),
  { density: "bar" },
);

const { t } = useI18n();

let clickOpenTimer: ReturnType<typeof setTimeout> | null = null;

function showInFileManagerLabel(): string {
  const platform = (navigator.platform || "").toLowerCase();
  const ua = (navigator.userAgent || "").toLowerCase();
  const probe = `${platform} ${ua}`;
  if (probe.includes("win")) return t("ctx.file.showInExplorer");
  if (probe.includes("mac")) return t("ctx.file.showInFinder");
  return t("ctx.file.showInLinuxFileManager");
}

const stagedPathsOrdered = computed(() => stagedPathList(status.value));
const workingEntries = computed(() => buildWorkingRows(status.value));
const workingPathsOrdered = computed(() => workingTreePathList(status.value));

const count = computed(() => {
  if (props.variant === "staged") return status.value?.staged.length ?? 0;
  return (status.value?.unstaged.length ?? 0) + (status.value?.untracked.length ?? 0);
});

const selectionSize = computed(() =>
  props.variant === "staged" ? changesSelStaged.value.size : changesSelWorking.value.size,
);

function isRowHighlighted(path: string) {
  const set = props.variant === "staged" ? changesSelStaged.value : changesSelWorking.value;
  if (set.size > 0) return set.has(path);
  return selectedPath.value === path;
}

function clearOpenTimer() {
  if (clickOpenTimer !== null) {
    clearTimeout(clickOpenTimer);
    clickOpenTimer = null;
  }
}

async function openInInspector(path: string, isUntracked: boolean) {
  if (props.variant === "staged") {
    await selectFileForDiff(path, true);
  } else if (isUntracked) {
    await selectFileForPreview(path);
  } else {
    await selectFileForDiff(path, false);
  }
}

function onRowClick(ev: MouseEvent, path: string, index: number, isUntracked: boolean) {
  const mod = ev.ctrlKey || ev.metaKey;
  const shift = ev.shiftKey;

  if (mod) {
    ev.preventDefault();
    if (props.variant === "staged") {
      const s = new Set(changesSelStaged.value);
      if (s.has(path)) s.delete(path);
      else s.add(path);
      changesSelStaged.value = s;
      setAnchorStaged(index);
    } else {
      const s = new Set(changesSelWorking.value);
      if (s.has(path)) s.delete(path);
      else s.add(path);
      changesSelWorking.value = s;
      setAnchorWorking(index);
    }
    return;
  }

  if (shift) {
    ev.preventDefault();
    const ordered =
      props.variant === "staged" ? stagedPathsOrdered.value : workingPathsOrdered.value;
    const anchor = props.variant === "staged" ? anchorIndexStaged : anchorIndexWorking;
    const lo = Math.min(anchor, index);
    const hi = Math.max(anchor, index);
    const range = new Set<string>();
    for (let i = lo; i <= hi; i++) {
      const p = ordered[i];
      if (p) range.add(p);
    }
    if (props.variant === "staged") {
      changesSelStaged.value = range;
    } else {
      changesSelWorking.value = range;
    }
    return;
  }

  if (ev.detail === 2) {
    clearOpenTimer();
    return;
  }

  if (props.variant === "staged") {
    changesSelStaged.value = new Set([path]);
    setAnchorStaged(index);
  } else {
    changesSelWorking.value = new Set([path]);
    setAnchorWorking(index);
  }

  clearOpenTimer();
  clickOpenTimer = window.setTimeout(() => {
    clickOpenTimer = null;
    void openInInspector(path, isUntracked);
  }, 220);
}

function onRowDblClick(path: string) {
  clearOpenTimer();
  if (props.variant === "staged") {
    void unstagePaths([path]);
  } else {
    void stagePaths([path]);
  }
}

async function bulkStage() {
  const paths = [...changesSelWorking.value];
  if (paths.length === 0) return;
  await stagePaths(paths);
}

async function bulkUnstage() {
  const paths = [...changesSelStaged.value];
  if (paths.length === 0) return;
  await unstagePaths(paths);
}

const pad = computed(() => (props.density === "bar" ? "p-2" : "px-2 py-1"));

function statusDotClass(group: "staged" | "unstaged" | "untracked", label: string): string {
  if (group === "untracked" || label === "??" || label === "A") {
    return "bg-emerald-500";
  }
  if (label === "D") {
    return "bg-rose-500";
  }
  if (label === "R") {
    return "bg-sky-500";
  }
  if (label === "M" || group === "unstaged" || group === "staged") {
    return "bg-amber-400";
  }
  return "bg-zinc-400";
}

const ctxOpen = ref(false);
const ctxX = ref(0);
const ctxY = ref(0);

function onRowContext(
  ev: MouseEvent,
  path: string,
  index: number,
  _isUntracked: boolean,
) {
  if (props.variant === "staged") {
    if (!changesSelStaged.value.has(path)) {
      changesSelStaged.value = new Set([path]);
      setAnchorStaged(index);
    }
  } else if (!changesSelWorking.value.has(path)) {
    changesSelWorking.value = new Set([path]);
    setAnchorWorking(index);
  }
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

const ctxItems = computed((): GkMenuItem[] => {
  if (props.variant === "staged") {
    if (changesSelStaged.value.size === 0) return [];
    return [
      { id: "unstage", label: t("git.unstage") },
      { id: "ignore-file", label: t("ctx.file.ignoreFile") },
      { id: "reveal", label: showInFileManagerLabel() },
      { id: "copy", label: t("ctx.file.copyPath") },
    ];
  }
  const sel = [...changesSelWorking.value];
  if (sel.length === 0) return [];
  const { unstaged, untracked } = partitionWorkingPaths(status.value, sel);
  const items: GkMenuItem[] = [{ id: "stage", label: t("git.stage") }];
  if (unstaged.length > 0) {
    items.push({ id: "discard", label: t("ctx.file.discardChanges"), danger: true });
  }
  if (untracked.length > 0) {
    items.push({ id: "delete", label: t("ctx.file.deleteUntracked"), danger: true });
  }
  items.push({ id: "ignore-file", label: t("ctx.file.ignoreFile") });
  items.push({ id: "reveal", label: showInFileManagerLabel() });
  items.push({ id: "copy", label: t("ctx.file.copyPath") });
  return items;
});

async function onCtxSelect(id: string) {
  errorBanner.value = "";
  try {
    if (props.variant === "staged") {
      const sel = [...changesSelStaged.value];
      if (sel.length === 0) return;
      if (id === "unstage") {
        await unstagePaths(sel);
      } else if (id === "ignore-file") {
        await ignorePath(sel[0]!, false);
      } else if (id === "reveal") {
        await showPathInFileManager(sel[0]!);
      } else if (id === "copy") {
        await navigator.clipboard.writeText(sel.join("\n"));
      }
      return;
    }

    const sel = [...changesSelWorking.value];
    if (sel.length === 0) return;
    const { unstaged, untracked } = partitionWorkingPaths(status.value, sel);

    if (id === "stage") {
      await stagePaths(sel);
    } else if (id === "ignore-file") {
      await ignorePath(sel[0]!, false);
    } else if (id === "discard") {
      if (unstaged.length === 0) return;
      const ok = await showConfirmDialog({
        title: t("ctx.file.discardDialogTitle"),
        message:
          unstaged.length === 1
            ? t("ctx.file.confirmDiscard", { path: unstaged[0]! })
            : t("ctx.file.confirmDiscardMany", { count: unstaged.length }),
      });
      if (!ok) return;
      await discardWorkdirPaths(unstaged);
    } else if (id === "delete") {
      if (untracked.length === 0) return;
      if (untracked.length === 1) {
        if (!window.confirm(t("ctx.file.confirmDeleteUntracked", { path: untracked[0]! }))) return;
      } else if (
        !window.confirm(t("ctx.file.confirmDeleteUntrackedMany", { count: untracked.length }))
      ) {
        return;
      }
      for (const p of untracked) {
        await deleteUntrackedPath(p);
      }
    } else if (id === "copy") {
      await navigator.clipboard.writeText(sel.join("\n"));
    } else if (id === "reveal") {
      await showPathInFileManager(sel[0]!);
    }
  } catch (e) {
    errorBanner.value = String(e);
  }
}
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 flex-col">
    <div
      class="flex h-9 shrink-0 flex-nowrap items-center justify-between gap-1 border-b border-zinc-200 px-2 py-1 dark:border-white/10"
    >
      <div class="flex min-w-0 items-center gap-2">
        <span
          class="text-[10px] font-semibold uppercase tracking-wide"
          :class="
            variant === 'staged'
              ? 'text-violet-600 dark:text-violet-300'
              : 'text-amber-700 dark:text-amber-300/90'
          "
        >
          <template v-if="variant === 'staged'">{{ t("git.staged") }}</template>
          <template v-else>{{ t("gk.changesWorkingTree") }}</template>
        </span>
        <span class="text-[10px] text-neutral-500">{{ count }}</span>
      </div>
      <div class="flex h-6 min-w-0 shrink-0 items-center justify-end">
        <button
          v-if="variant === 'staged' && selectionSize > 0"
          type="button"
          class="rounded px-2 py-0.5 text-[10px] font-medium uppercase text-neutral-500 hover:bg-white/10 dark:text-neutral-400"
          @click="bulkUnstage"
        >
          {{ t("gk.unstageSelected", { count: selectionSize }) }}
        </button>
        <button
          v-else-if="variant === 'working' && selectionSize > 0"
          type="button"
          class="rounded px-2 py-0.5 text-[10px] font-medium uppercase text-emerald-600 hover:bg-emerald-500/15 dark:text-emerald-400"
          @click="bulkStage"
        >
          {{ t("gk.stageSelected", { count: selectionSize }) }}
        </button>
      </div>
    </div>

    <!-- Staged list -->
    <ul v-if="variant === 'staged'" :class="['min-h-0 flex-1 space-y-0.5 overflow-y-auto', pad]">
      <li
        v-for="(e, index) in status?.staged ?? []"
        :key="'s-' + e.path"
        class="group flex cursor-default select-none items-center gap-1.5 rounded-md px-1.5 py-1 text-[12px]"
        :class="isRowHighlighted(e.path) ? 'bg-white/15 ring-1 ring-white/10' : 'hover:bg-white/5'"
        @click="onRowClick($event, e.path, index, false)"
        @dblclick="onRowDblClick(e.path)"
        @contextmenu.prevent.stop="onRowContext($event, e.path, index, false)"
      >
        <span
          class="h-2 w-2 shrink-0 rounded-full ring-1 ring-black/20 dark:ring-white/25"
          :class="statusDotClass('staged', e.label)"
          :title="e.label"
          aria-hidden="true"
        />
        <GkFileTypeIcon :path="e.path" compact />
        <span class="min-w-0 flex-1 truncate text-left text-neutral-800 dark:text-neutral-200">
          {{ e.path }}
        </span>
        <button
          type="button"
          class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium uppercase text-neutral-500 opacity-0 transition-opacity hover:bg-white/10 group-hover:opacity-100 dark:text-neutral-400"
          @click.stop="unstagePaths([e.path])"
        >
          {{ t("git.unstage") }}
        </button>
      </li>
      <li v-if="status && !status.staged.length" class="py-3 text-center text-[11px] text-neutral-500">
        {{ t("git.sectionEmpty") }}
      </li>
    </ul>

    <!-- Working tree (unstaged + untracked) -->
    <ul v-else :class="['min-h-0 flex-1 space-y-0.5 overflow-y-auto', pad]">
      <li
        v-for="(row, index) in workingEntries"
        :key="'w-' + row.path"
        class="group flex cursor-default select-none items-center gap-1.5 rounded-md px-1.5 py-1 text-[12px]"
        :class="isRowHighlighted(row.path) ? 'bg-white/15 ring-1 ring-white/10' : 'hover:bg-white/5'"
        @click="onRowClick($event, row.path, index, row.isUntracked)"
        @dblclick="onRowDblClick(row.path)"
        @contextmenu.prevent.stop="onRowContext($event, row.path, index, row.isUntracked)"
      >
        <span
          class="h-2 w-2 shrink-0 rounded-full ring-1 ring-black/20 dark:ring-white/25"
          :class="statusDotClass(row.isUntracked ? 'untracked' : 'unstaged', row.label)"
          :title="row.label"
          aria-hidden="true"
        />
        <GkFileTypeIcon :path="row.path" compact />
        <span
          class="min-w-0 flex-1 truncate text-left"
          :class="row.isUntracked ? 'text-neutral-600 dark:text-neutral-400' : 'text-neutral-800 dark:text-neutral-200'"
        >
          {{ row.path }}
        </span>
        <button
          type="button"
          class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium uppercase text-emerald-600 opacity-0 transition-opacity hover:bg-emerald-500/15 group-hover:opacity-100 dark:text-emerald-400"
          @click.stop="stagePaths([row.path])"
        >
          {{ t("git.stage") }}
        </button>
      </li>
      <li v-if="status && workingEntries.length === 0" class="py-3 text-center text-[11px] text-neutral-500">
        {{ t("git.sectionEmpty") }}
      </li>
    </ul>

    <GkContextMenu
      :open="ctxOpen"
      :x="ctxX"
      :y="ctxY"
      :items="ctxItems"
      @close="ctxOpen = false"
      @select="onCtxSelect"
    />
  </div>
</template>
