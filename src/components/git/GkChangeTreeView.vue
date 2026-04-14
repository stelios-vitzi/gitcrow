<script setup lang="ts">
import { ChevronDown, ChevronRight, Folder } from "lucide-vue-next";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { GkMenuItem } from "../../types/contextMenu";
import type { ChangeTreeNode } from "../../utils/changePathsToTree";
import {
  collectDescendantFileRefs,
  collectVisibleFilePaths,
  flattenChangeTree,
} from "../../utils/changePathsToTree";
import { showConfirmDialog } from "../../stores/appModal";
import {
  anchorIndexStaged,
  anchorIndexWorking,
  changesSelStaged,
  changesSelWorking,
  setAnchorStaged,
  setAnchorWorking,
} from "../../stores/changesSelection";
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

const props = defineProps<{
  nodes: ChangeTreeNode[];
  variant: "staged" | "working";
}>();

const { t } = useI18n();

const collapsedDirs = ref(new Set<string>());

function showInFileManagerLabel(): string {
  const platform = (navigator.platform || "").toLowerCase();
  const ua = (navigator.userAgent || "").toLowerCase();
  const probe = `${platform} ${ua}`;
  if (probe.includes("win")) return t("ctx.file.showInExplorer");
  if (probe.includes("mac")) return t("ctx.file.showInFinder");
  return t("ctx.file.showInLinuxFileManager");
}

/** Base indent per depth; file rows add extra padding so files sit right of their parent dir. */
const TREE_INDENT_STEP = 14;
const FILE_ROW_EXTRA_PAD = 12;

function rowPad(depth: number, kind: "dir" | "file") {
  return depth * TREE_INDENT_STEP + (kind === "file" ? FILE_ROW_EXTRA_PAD : 0);
}

const rows = computed(() => flattenChangeTree(props.nodes, collapsedDirs.value));

const orderedFilePaths = computed(() => collectVisibleFilePaths(props.nodes, collapsedDirs.value));

function toggleDir(path: string) {
  const next = new Set(collapsedDirs.value);
  if (next.has(path)) next.delete(path);
  else next.add(path);
  collapsedDirs.value = next;
}

function isDirCollapsed(path: string) {
  return collapsedDirs.value.has(path);
}

let dirToggleTimer: ReturnType<typeof setTimeout> | null = null;

function clearDirToggleTimer() {
  if (dirToggleTimer !== null) {
    clearTimeout(dirToggleTimer);
    dirToggleTimer = null;
  }
}

function pathsUnderDir(dirPath: string) {
  const files = collectDescendantFileRefs(props.nodes, dirPath).map((r) => r.path);
  // For untracked empty/new directories, stage the directory path itself.
  if (files.length === 0) return [dirPath];
  return files;
}

function runDirBulkStageUnstage(dirPath: string) {
  const paths = pathsUnderDir(dirPath);
  if (paths.length === 0) return;
  if (props.variant === "staged") {
    void unstagePaths(paths);
  } else {
    void stagePaths(paths);
  }
}

function onDirRowClick(ev: MouseEvent, dirPath: string) {
  if (ev.ctrlKey || ev.metaKey) {
    ev.preventDefault();
    clearDirToggleTimer();
    toggleDirPathsInSelection(dirPath);
    return;
  }
  if (ev.shiftKey) {
    ev.preventDefault();
    clearDirToggleTimer();
    rangeSelectDir(dirPath);
    return;
  }
  if (ev.detail !== 1) return;
  clearDirToggleTimer();
  dirToggleTimer = window.setTimeout(() => {
    dirToggleTimer = null;
    toggleDir(dirPath);
  }, 220);
}

function onDirRowDblClick(ev: MouseEvent, dirPath: string) {
  clearDirToggleTimer();
  ev.preventDefault();
  runDirBulkStageUnstage(dirPath);
}

function toggleDirPathsInSelection(dirPath: string) {
  const paths = pathsUnderDir(dirPath);
  if (paths.length === 0) return;
  const cur = props.variant === "staged" ? changesSelStaged.value : changesSelWorking.value;
  const allIn = paths.every((p) => cur.has(p));
  const next = new Set(cur);
  if (allIn) {
    for (const p of paths) next.delete(p);
  } else {
    for (const p of paths) next.add(p);
  }
  const indices = paths.map((p) => fileIndex(p)).filter((i) => i >= 0);
  const anchor = indices.length ? Math.min(...indices) : -1;
  if (props.variant === "staged") {
    changesSelStaged.value = next;
    if (anchor >= 0) setAnchorStaged(anchor);
  } else {
    changesSelWorking.value = next;
    if (anchor >= 0) setAnchorWorking(anchor);
  }
}

function rangeSelectDir(dirPath: string) {
  const paths = pathsUnderDir(dirPath);
  if (paths.length === 0) return;
  const indices = paths.map((p) => fileIndex(p)).filter((i) => i >= 0);
  if (indices.length === 0) return;
  const minI = Math.min(...indices);
  const maxI = Math.max(...indices);
  const anchor = props.variant === "staged" ? anchorIndexStaged : anchorIndexWorking;
  const lo = Math.min(anchor, minI);
  const hi = Math.max(anchor, maxI);
  const range = new Set<string>();
  const ordered = orderedFilePaths.value;
  for (let i = lo; i <= hi; i++) {
    const p = ordered[i];
    if (p) range.add(p);
  }
  if (props.variant === "staged") changesSelStaged.value = range;
  else changesSelWorking.value = range;
}

function isRowHighlighted(path: string) {
  const set = props.variant === "staged" ? changesSelStaged.value : changesSelWorking.value;
  if (set.size > 0) return set.has(path);
  return selectedPath.value === path;
}

let clickOpenTimer: ReturnType<typeof setTimeout> | null = null;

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

function fileIndex(path: string) {
  return orderedFilePaths.value.indexOf(path);
}

function onFileClick(ev: MouseEvent, path: string, isUntracked: boolean) {
  const index = fileIndex(path);
  if (index < 0) return;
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
    const ordered = orderedFilePaths.value;
    const anchor = props.variant === "staged" ? anchorIndexStaged : anchorIndexWorking;
    const lo = Math.min(anchor, index);
    const hi = Math.max(anchor, index);
    const range = new Set<string>();
    for (let i = lo; i <= hi; i++) {
      const p = ordered[i];
      if (p) range.add(p);
    }
    if (props.variant === "staged") changesSelStaged.value = range;
    else changesSelWorking.value = range;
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

function onFileDblClick(path: string) {
  clearOpenTimer();
  if (props.variant === "staged") {
    void unstagePaths([path]);
  } else {
    void stagePaths([path]);
  }
}

const ctxOpen = ref(false);
const ctxX = ref(0);
const ctxY = ref(0);
const ctxPath = ref<string | null>(null);
const ctxIsDir = ref(false);

function onDirContext(ev: MouseEvent, dirPath: string) {
  const refs = collectDescendantFileRefs(props.nodes, dirPath);
  const paths = refs.map((r) => r.path);
  const indices = paths.map((p) => fileIndex(p)).filter((i) => i >= 0);
  const minIdx = indices.length ? Math.min(...indices) : 0;
  if (props.variant === "staged") {
    changesSelStaged.value = new Set(paths);
    setAnchorStaged(minIdx);
  } else {
    changesSelWorking.value = new Set(paths);
    setAnchorWorking(minIdx);
  }
  ctxIsDir.value = true;
  ctxPath.value = dirPath;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

function onRowContext(
  ev: MouseEvent,
  path: string,
  _group: "staged" | "unstaged" | "untracked",
  index: number,
) {
  ctxIsDir.value = false;
  if (props.variant === "staged") {
    if (!changesSelStaged.value.has(path)) {
      changesSelStaged.value = new Set([path]);
      setAnchorStaged(index);
    }
  } else if (!changesSelWorking.value.has(path)) {
    changesSelWorking.value = new Set([path]);
    setAnchorWorking(index);
  }
  ctxPath.value = path;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

const ctxItems = computed((): GkMenuItem[] => {
  const path = ctxPath.value;
  if (!path) return [];
  if (ctxIsDir.value) {
    const refs = collectDescendantFileRefs(props.nodes, path);
    if (refs.length === 0) {
      return [
        { id: "ignore-dir", label: t("ctx.file.ignoreDirectory") },
        { id: "reveal", label: showInFileManagerLabel() },
        { id: "copy", label: t("ctx.file.copyFolderPath") },
      ];
    }
    if (props.variant === "staged") {
      return [
        { id: "unstage-all", label: t("ctx.file.unstageAllInFolder") },
        { id: "ignore-dir", label: t("ctx.file.ignoreDirectory") },
        { id: "reveal", label: showInFileManagerLabel() },
        { id: "copy", label: t("ctx.file.copyFolderPath") },
      ];
    }
    const unstaged = refs.filter((r) => r.group === "unstaged");
    const untracked = refs.filter((r) => r.group === "untracked");
    const items: GkMenuItem[] = [{ id: "stage-all", label: t("ctx.file.stageAllInFolder") }];
    if (unstaged.length > 0) {
      items.push({
        id: "discard-all",
        label: t("ctx.file.discardAllInFolder"),
        danger: true,
      });
    }
    if (untracked.length > 0) {
      items.push({
        id: "delete-untracked-all",
        label: t("ctx.file.deleteUntrackedAllInFolder"),
        danger: true,
      });
    }
    items.push({ id: "reveal", label: showInFileManagerLabel() });
    items.push({ id: "ignore-dir", label: t("ctx.file.ignoreDirectory") });
    items.push({ id: "copy", label: t("ctx.file.copyFolderPath") });
    return items;
  }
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
  const path = ctxPath.value;
  if (!path) return;
  errorBanner.value = "";
  try {
    if (ctxIsDir.value) {
      const refs = collectDescendantFileRefs(props.nodes, path);
      if (id === "unstage-all") {
        const paths = refs.map((r) => r.path);
        if (paths.length > 0) await unstagePaths(paths);
      } else if (id === "stage-all") {
        const paths = refs.map((r) => r.path);
        if (paths.length > 0) await stagePaths(paths);
      } else if (id === "discard-all") {
        const paths = refs.filter((r) => r.group === "unstaged").map((r) => r.path);
        if (paths.length === 0) return;
        const ok = await showConfirmDialog({
          title: t("ctx.file.discardDialogTitle"),
          message: t("ctx.file.confirmDiscardFolder", { path, count: paths.length }),
        });
        if (!ok) return;
        await discardWorkdirPaths(paths);
      } else if (id === "delete-untracked-all") {
        const paths = refs.filter((r) => r.group === "untracked").map((r) => r.path);
        if (paths.length === 0) return;
        if (
          !window.confirm(t("ctx.file.confirmDeleteUntrackedFolder", { path, count: paths.length }))
        )
          return;
        for (const p of paths) {
          await deleteUntrackedPath(p);
        }
      } else if (id === "copy") {
        await navigator.clipboard.writeText(path);
      } else if (id === "ignore-dir") {
        await ignorePath(path, true);
      } else if (id === "reveal") {
        await showPathInFileManager(path);
      }
      return;
    }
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

function onCtxClose() {
  ctxOpen.value = false;
  ctxIsDir.value = false;
}

/** Filled folder glyph, slightly larger than file status icons (3.5 → 4). */
const folderIconClass = computed(() =>
  props.variant === "staged"
    ? "fill-violet-500 stroke-violet-800 dark:fill-violet-400 dark:stroke-violet-200"
    : "fill-amber-500 stroke-amber-900 dark:fill-amber-400 dark:stroke-amber-200",
);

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
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 flex-col">
    <ul class="min-h-0 flex-1 space-y-0.5 overflow-y-auto">
      <li
        v-for="(row, i) in rows"
        :key="row.type === 'dir' ? 'd-' + row.path + i : 'f-' + row.file.path"
      >
        <div
          v-if="row.type === 'dir'"
          class="flex w-full cursor-default select-none items-center gap-1 rounded-md px-1.5 py-1 text-left text-[12px] text-neutral-700 hover:bg-white/5 dark:text-neutral-300"
          :style="{ paddingLeft: `${rowPad(row.depth, 'dir')}px` }"
          @click="onDirRowClick($event, row.path)"
          @dblclick="onDirRowDblClick($event, row.path)"
          @contextmenu.prevent.stop="onDirContext($event, row.path)"
        >
          <ChevronDown
            v-if="!isDirCollapsed(row.path)"
            class="h-3.5 w-3.5 shrink-0 text-neutral-500 dark:text-neutral-400"
            aria-hidden="true"
          />
          <ChevronRight
            v-else
            class="h-3.5 w-3.5 shrink-0 text-neutral-500 dark:text-neutral-400"
            aria-hidden="true"
          />
          <Folder
            class="h-4 w-4 shrink-0 [&>path]:stroke-[1.5]"
            :class="folderIconClass"
            aria-hidden="true"
          />
          <span class="min-w-0 truncate">{{ row.name }}/</span>
        </div>
        <div
          v-else
          class="group flex cursor-default select-none items-center gap-1 rounded-md px-1.5 py-1 text-[12px]"
          :class="isRowHighlighted(row.file.path) ? 'bg-white/15 ring-1 ring-white/10' : 'hover:bg-white/5'"
          :style="{ paddingLeft: `${rowPad(row.depth, 'file')}px` }"
          @click="onFileClick($event, row.file.path, row.file.group === 'untracked')"
          @dblclick="onFileDblClick(row.file.path)"
          @contextmenu.prevent.stop="
            onRowContext($event, row.file.path, row.file.group, fileIndex(row.file.path))
          "
        >
          <span
            class="h-2 w-2 shrink-0 rounded-full ring-1 ring-black/20 dark:ring-white/25"
            :class="statusDotClass(row.file.group, row.file.label)"
            :title="row.file.label"
            aria-hidden="true"
          />
          <GkFileTypeIcon :path="row.file.path" compact />
          <span class="min-w-0 flex-1 truncate text-neutral-700 dark:text-neutral-300">{{
            row.file.path
          }}</span>
          <button
            v-if="variant === 'staged'"
            type="button"
            class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium uppercase text-neutral-500 opacity-0 transition-opacity hover:bg-white/10 group-hover:opacity-100 dark:text-neutral-400"
            @click.stop="unstagePaths([row.file.path])"
          >
            {{ t("git.unstage") }}
          </button>
          <button
            v-else
            type="button"
            class="shrink-0 rounded px-1 py-0.5 text-[10px] font-medium uppercase text-emerald-600 opacity-0 transition-opacity hover:bg-emerald-500/15 group-hover:opacity-100 dark:text-emerald-400"
            @click.stop="stagePaths([row.file.path])"
          >
            {{ t("git.stage") }}
          </button>
        </div>
      </li>
    </ul>
    <GkContextMenu
      :open="ctxOpen"
      :x="ctxX"
      :y="ctxY"
      :items="ctxItems"
      @close="onCtxClose"
      @select="onCtxSelect"
    />
  </div>
</template>
