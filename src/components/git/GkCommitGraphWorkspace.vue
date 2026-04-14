<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { layoutPrefs, setLayoutPref } from "../../stores/layoutPrefs";
import { commitInspectorTab } from "../../stores/shellUi";
import type { GkMenuItem } from "../../types/contextMenu";
import {
  cherryPickCommit,
  commitBrowseTree,
  commitChangedPaths,
  commitFilePatchText,
  commitPatchText,
  commitTreePreviewPath,
  commitTreePreviewText,
  createBranchAt,
  errorBanner,
  graphCommits,
  mergeCommit,
  rebaseOnto,
  selectCommitDiffFile,
  selectCommitTreeFile,
  selectCommitView,
  selectedCommitDetails,
  selectedCommitDiffPath,
  selectedCommitId,
  checkoutDetached,
  status,
  unpushedCommitOids,
} from "../../stores/repoWorkspace";
import CommitGraphView from "./CommitGraphView.vue";
import FileTree from "./FileTree.vue";
import GkContextMenu from "./GkContextMenu.vue";
import GkDiffContent from "./GkDiffContent.vue";

const { t } = useI18n();

const ctxOpen = ref(false);
const ctxX = ref(0);
const ctxY = ref(0);
const ctxOid = ref<string | null>(null);
const splitRowsActive = ref(false);
const splitChangesColsActive = ref(false);
const splitTreeColsActive = ref(false);

const currentBranchName = computed(() => {
  const b = status.value?.branch?.trim();
  return b || t("ctx.commit.mergeDetachedHead");
});

function isCommitInCurrentHeadHistory(oid: string): boolean {
  const head = graphCommits.value.find((c) => c.is_head)?.id;
  if (!head) return false;
  if (oid === head) return true;
  const byId = new Map(graphCommits.value.map((c) => [c.id, c] as const));
  const seen = new Set<string>();
  const stack: string[] = [head];
  while (stack.length > 0) {
    const cur = stack.pop()!;
    if (cur === oid) return true;
    if (seen.has(cur)) continue;
    seen.add(cur);
    const c = byId.get(cur);
    if (!c) continue;
    for (const p of c.parents) stack.push(p);
  }
  return false;
}

function onSelect(oid: string) {
  void selectCommitView(oid);
}

function onOpenContext(oid: string, ev: MouseEvent) {
  ctxOid.value = oid;
  ctxX.value = ev.clientX;
  ctxY.value = ev.clientY;
  ctxOpen.value = true;
}

const ctxItems = computed((): GkMenuItem[] => {
  const oid = ctxOid.value;
  if (!oid) return [];
  const items: GkMenuItem[] = [
    { id: "view", label: t("ctx.commit.viewPatch") },
    { id: "copy", label: t("ctx.commit.copyOid") },
    { id: "branch", label: t("ctx.commit.createBranch") },
    { id: "detach", label: t("ctx.commit.checkoutDetached") },
    { id: "rebase", label: t("ctx.commit.rebaseOnto") },
    { id: "cherry", label: t("ctx.commit.cherryPick") },
  ];
  const hasCurrentBranch = Boolean(status.value?.branch?.trim());
  const hideMerge = hasCurrentBranch && isCommitInCurrentHeadHistory(oid);
  if (!hideMerge) {
    items.splice(4, 0, {
      id: "merge",
      label: t("ctx.commit.mergeIntoBranch", { branch: currentBranchName.value }),
    });
  }
  return items;
});

async function onCtxSelect(id: string) {
  const oid = ctxOid.value;
  if (!oid) return;
  errorBanner.value = "";
  try {
    if (id === "view") {
      await selectCommitView(oid);
    } else if (id === "copy") {
      await navigator.clipboard.writeText(oid);
    } else if (id === "branch") {
      const name = window.prompt(t("ctx.branchNamePrompt"), "");
      if (name === null) return;
      await createBranchAt(name, oid, true);
    } else if (id === "detach") {
      await checkoutDetached(oid);
    } else if (id === "rebase") {
      if (!window.confirm(t("ctx.commit.confirmRebase"))) return;
      await rebaseOnto(oid);
    } else if (id === "merge") {
      const branch = currentBranchName.value;
      const row = graphCommits.value.find((c) => c.id === oid);
      const summary = row?.summary?.trim() || "";
      const label =
        summary.length > 72 ? `${summary.slice(0, 72)}…` : summary || oid.slice(0, 7);
      if (!window.confirm(t("ctx.commit.confirmMerge", { branch, label }))) return;
      await mergeCommit(oid);
    } else if (id === "cherry") {
      await cherryPickCommit(oid);
    }
  } catch (e) {
    errorBanner.value = String(e);
  }
}

const commitTimeLabel = computed(() => {
  const u = selectedCommitDetails.value?.timeUnix;
  if (u == null) return "";
  return new Date(u * 1000).toLocaleString();
});

async function onPickChangedPath(path: string) {
  await selectCommitDiffFile(path);
}

function onMainRowsResizeStart(ev: PointerEvent) {
  ev.preventDefault();
  splitRowsActive.value = true;
  const host = (ev.currentTarget as HTMLElement).closest("[data-graph-split-host]") as HTMLElement | null;
  if (!host) return;
  const onMove = (moveEv: PointerEvent) => {
    const r = host.getBoundingClientRect();
    if (r.height <= 0) return;
    const pct = ((moveEv.clientY - r.top) / r.height) * 100;
    setLayoutPref("graphTopPanePct", Math.round(Math.min(80, Math.max(30, pct))));
  };
  const onUp = () => {
    splitRowsActive.value = false;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

function onChangesColsResizeStart(ev: PointerEvent) {
  ev.preventDefault();
  splitChangesColsActive.value = true;
  const host = (ev.currentTarget as HTMLElement).closest("[data-commit-changes-host]") as HTMLElement | null;
  if (!host) return;
  const onMove = (moveEv: PointerEvent) => {
    const r = host.getBoundingClientRect();
    const width = Math.round(Math.min(520, Math.max(200, moveEv.clientX - r.left)));
    setLayoutPref("commitInspectorListWidth", width);
  };
  const onUp = () => {
    splitChangesColsActive.value = false;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

function onTreeColsResizeStart(ev: PointerEvent) {
  ev.preventDefault();
  splitTreeColsActive.value = true;
  const host = (ev.currentTarget as HTMLElement).closest("[data-commit-tree-host]") as HTMLElement | null;
  if (!host) return;
  const onMove = (moveEv: PointerEvent) => {
    const r = host.getBoundingClientRect();
    const width = Math.round(Math.min(560, Math.max(220, moveEv.clientX - r.left)));
    setLayoutPref("commitTreeListWidth", width);
  };
  const onUp = () => {
    splitTreeColsActive.value = false;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}
</script>

<template>
  <section class="flex min-h-0 min-w-0 flex-1 flex-col bg-white dark:bg-[#14171e]" data-graph-split-host>
    <div
      class="flex min-h-0 flex-col border-b border-zinc-200 dark:border-white/10"
      :style="{ height: `${layoutPrefs.graphTopPanePct}%` }"
    >
      <header
        class="flex h-9 shrink-0 items-center border-b border-zinc-200 px-3 text-[11px] font-semibold uppercase tracking-wide text-zinc-500 dark:border-white/10 dark:text-neutral-500"
      >
        {{ t("git.graphTitle") }}
      </header>
      <div class="flex min-h-0 flex-1 flex-col p-2">
        <CommitGraphView
          :commits="graphCommits"
          :selected-id="selectedCommitId"
          :unpushed-ids="unpushedCommitOids"
          :checkout-branch="status?.branch ?? null"
          @select="onSelect"
          @open-context="onOpenContext"
        />
      </div>
    </div>

    <div
      class="h-1 shrink-0 cursor-row-resize bg-transparent transition-colors hover:bg-violet-500/30"
      :class="splitRowsActive ? 'bg-violet-500/40' : ''"
      @pointerdown="onMainRowsResizeStart"
    />

    <div class="flex min-h-0 flex-1 flex-col">
      <div
        class="flex h-9 shrink-0 items-center gap-1 border-b border-zinc-200 px-2 dark:border-white/10"
        role="tablist"
        :aria-label="t('gk.commitInspectorTabs')"
      >
        <button
          type="button"
          role="tab"
          class="rounded-md px-2.5 py-1 text-[11px] font-semibold transition-colors"
          :class="
            commitInspectorTab === 'commit'
              ? 'bg-zinc-200 text-zinc-900 dark:bg-white/15 dark:text-white'
              : 'text-neutral-600 hover:bg-zinc-100 dark:text-neutral-400 dark:hover:bg-white/5'
          "
          :aria-selected="commitInspectorTab === 'commit'"
          @click="commitInspectorTab = 'commit'"
        >
          {{ t("gk.commitInspectorCommit") }}
        </button>
        <button
          type="button"
          role="tab"
          class="rounded-md px-2.5 py-1 text-[11px] font-semibold transition-colors"
          :class="
            commitInspectorTab === 'changes'
              ? 'bg-zinc-200 text-zinc-900 dark:bg-white/15 dark:text-white'
              : 'text-neutral-600 hover:bg-zinc-100 dark:text-neutral-400 dark:hover:bg-white/5'
          "
          :aria-selected="commitInspectorTab === 'changes'"
          @click="commitInspectorTab = 'changes'"
        >
          {{ t("gk.commitInspectorChanges") }}
        </button>
        <button
          type="button"
          role="tab"
          class="rounded-md px-2.5 py-1 text-[11px] font-semibold transition-colors"
          :class="
            commitInspectorTab === 'tree'
              ? 'bg-zinc-200 text-zinc-900 dark:bg-white/15 dark:text-white'
              : 'text-neutral-600 hover:bg-zinc-100 dark:text-neutral-400 dark:hover:bg-white/5'
          "
          :aria-selected="commitInspectorTab === 'tree'"
          @click="commitInspectorTab = 'tree'"
        >
          {{ t("gk.commitInspectorTree") }}
        </button>
      </div>

      <div class="min-h-0 flex-1 overflow-hidden bg-zinc-50 dark:bg-[#1a1f2a]">
        <div v-if="!selectedCommitId" class="flex h-full items-center justify-center p-6">
          <p class="max-w-sm text-center text-xs text-zinc-500 dark:text-neutral-500">
            {{ t("git.selectCommitHint") }}
          </p>
        </div>

        <template v-else>
          <!-- Commit: metadata + full patch -->
          <div
            v-show="commitInspectorTab === 'commit'"
            class="flex h-full min-h-0 flex-col overflow-y-auto p-3"
          >
            <div
              v-if="selectedCommitDetails"
              class="mb-3 space-y-1 rounded-lg border border-zinc-200 bg-white p-3 text-[12px] dark:border-white/10 dark:bg-[#14171e]"
            >
              <p class="font-mono text-[11px] text-violet-700 dark:text-violet-300">
                {{ selectedCommitDetails.id }}
              </p>
              <p class="font-semibold text-zinc-900 dark:text-neutral-100">{{ selectedCommitDetails.summary }}</p>
              <p v-if="selectedCommitDetails.body.trim()" class="whitespace-pre-wrap text-neutral-700 dark:text-neutral-300">
                {{ selectedCommitDetails.body }}
              </p>
              <p class="text-neutral-600 dark:text-neutral-400">
                {{ selectedCommitDetails.author }}
                <span v-if="selectedCommitDetails.authorEmail" class="text-neutral-500"
                  >&lt;{{ selectedCommitDetails.authorEmail }}&gt;</span
                >
              </p>
              <p class="text-[11px] text-neutral-500">{{ commitTimeLabel }}</p>
            </div>
            <GkDiffContent v-if="commitPatchText" :text="commitPatchText" />
            <p v-else class="text-xs text-zinc-500 dark:text-neutral-500">{{ t("git.commitEmptyPatch") }}</p>
          </div>

          <!-- Changes: paths | file patch -->
          <div
            v-show="commitInspectorTab === 'changes'"
            class="flex h-full min-h-0 flex-row divide-x divide-zinc-200 dark:divide-white/10"
            data-commit-changes-host
          >
            <ul
              class="shrink-0 overflow-y-auto p-2"
              :style="{ width: `${layoutPrefs.commitInspectorListWidth}px`, maxWidth: '100%' }"
            >
              <li v-for="p in commitChangedPaths" :key="'c-' + p">
                <button
                  type="button"
                  class="w-full truncate rounded px-2 py-1.5 text-left font-mono text-[11px] text-zinc-800 hover:bg-zinc-200/80 dark:text-neutral-200 dark:hover:bg-white/10"
                  :class="
                    selectedCommitDiffPath === p ? 'bg-violet-500/15 font-medium text-violet-900 dark:text-violet-200' : ''
                  "
                  @click="onPickChangedPath(p)"
                >
                  {{ p }}
                </button>
              </li>
              <li v-if="!commitChangedPaths.length" class="py-4 text-center text-[11px] text-neutral-500">
                {{ t("git.commitEmptyPatch") }}
              </li>
            </ul>
            <div
              class="w-1 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-violet-500/30"
              :class="splitChangesColsActive ? 'bg-violet-500/40' : ''"
              @pointerdown="onChangesColsResizeStart"
            />
            <div class="min-h-0 min-w-0 flex-1 overflow-y-auto p-2">
              <GkDiffContent v-if="commitFilePatchText" :text="commitFilePatchText" />
              <p v-else class="text-xs text-zinc-500 dark:text-neutral-500">{{ t("git.noFileSelected") }}</p>
            </div>
          </div>

          <!-- Tree at commit -->
          <div
            v-show="commitInspectorTab === 'tree'"
            class="flex h-full min-h-0 flex-row divide-x divide-zinc-200 dark:divide-white/10"
            data-commit-tree-host
          >
            <div
              class="shrink-0 overflow-y-auto p-2"
              :style="{ width: `${layoutPrefs.commitTreeListWidth}px`, maxWidth: '100%' }"
            >
              <FileTree
                v-if="commitBrowseTree.length"
                :nodes="commitBrowseTree"
                @pick="(p) => void selectCommitTreeFile(p)"
              />
              <p v-else class="py-4 text-center text-[11px] text-neutral-500">{{ t("git.sectionEmpty") }}</p>
            </div>
            <div
              class="w-1 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-violet-500/30"
              :class="splitTreeColsActive ? 'bg-violet-500/40' : ''"
              @pointerdown="onTreeColsResizeStart"
            />
            <div class="min-h-0 min-w-0 flex-1 overflow-y-auto p-3">
              <p
                v-if="commitTreePreviewPath"
                class="mb-2 font-mono text-[11px] text-neutral-500"
              >
                {{ commitTreePreviewPath }}
              </p>
              <pre
                v-if="commitTreePreviewPath"
                class="font-mono text-[12px] leading-relaxed text-zinc-800 selection:bg-violet-500/20 dark:text-neutral-200"
                >{{ commitTreePreviewText }}</pre
              >
              <p v-else class="text-xs text-zinc-500 dark:text-neutral-500">{{ t("gk.commitTreePickFile") }}</p>
            </div>
          </div>
        </template>
      </div>
    </div>

    <GkContextMenu
      :open="ctxOpen"
      :x="ctxX"
      :y="ctxY"
      :items="ctxItems"
      @close="ctxOpen = false"
      @select="onCtxSelect"
    />
  </section>
</template>
