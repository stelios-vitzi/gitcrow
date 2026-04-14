<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useI18n } from "vue-i18n";
import { focusChangesNav, shellModals, showLeftPanel } from "../../stores/shellUi";
import { openWindowPrefsModal } from "../../stores/windowPrefsModal";
import {
  cherryPickAbort,
  cherryPickContinue,
  closeCurrentTab,
  createBranchAt,
  errorBanner,
  graphCommits,
  mergeAbort,
  normalizeRepoPath,
  openRepository,
  rebaseAbort,
  rebaseContinue,
  redoLastGitAction,
  undoLastGitAction,
} from "../../stores/repoWorkspace";
import { runRemoteGitOp } from "../../stores/remoteSync";

const { t } = useI18n();

/** Only one top-level menu open at a time (desktop menu bar behavior). */
function onMenuToggle(ev: Event) {
  const opened = ev.currentTarget as HTMLDetailsElement | null;
  if (!opened?.open) return;
  const nav = opened.closest("nav");
  if (!nav) return;
  nav.querySelectorAll<HTMLDetailsElement>("details.gk-menu").forEach((el) => {
    if (el !== opened) el.open = false;
  });
}

function closeDetails(ev: Event) {
  (ev.currentTarget as HTMLElement | null)?.closest("details")?.removeAttribute("open");
}

async function menuOpenRepo(ev: Event) {
  closeDetails(ev);
  const r = await open({ directory: true, multiple: false });
  if (r === null) return;
  const path = Array.isArray(r) ? r[0] : r;
  errorBanner.value = "";
  try {
    await openRepository(normalizeRepoPath(path));
  } catch (e) {
    errorBanner.value = t("git.errorOpen") + ": " + String(e);
  }
}

async function menuNewTab(ev: Event) {
  await menuOpenRepo(ev);
}

function menuClone(ev: Event) {
  closeDetails(ev);
  shellModals.clone = true;
}

async function menuCloseTab(ev: Event) {
  closeDetails(ev);
  await closeCurrentTab();
}

function menuPreferences(ev: Event) {
  closeDetails(ev);
  openWindowPrefsModal();
}

async function menuQuit(ev: Event) {
  closeDetails(ev);
  try {
    await invoke("quit_app");
  } catch {
    window.close();
  }
}

function menuToggleLeft(ev: Event) {
  closeDetails(ev);
  showLeftPanel.value = !showLeftPanel.value;
}

function menuFocusChanges(ev: Event) {
  closeDetails(ev);
  focusChangesNav();
}

async function menuRemote(ev: Event, kind: "fetch" | "pull" | "push") {
  closeDetails(ev);
  await runRemoteGitOp(kind);
}

async function menuNewBranch(ev: Event) {
  closeDetails(ev);
  const oid = graphCommits.value.find((c) => c.is_head)?.id ?? graphCommits.value[0]?.id;
  if (!oid) {
    errorBanner.value = t("gk.newBranchNoCommits");
    return;
  }
  const name = window.prompt(t("ctx.branchNamePrompt"), "");
  if (name === null) return;
  errorBanner.value = "";
  try {
    await createBranchAt(name, oid, true);
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function menuUndo(ev: Event) {
  closeDetails(ev);
  errorBanner.value = "";
  try {
    await undoLastGitAction();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function menuRedo(ev: Event) {
  closeDetails(ev);
  errorBanner.value = "";
  try {
    await redoLastGitAction();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function menuRebaseContinue(ev: Event) {
  closeDetails(ev);
  errorBanner.value = "";
  try {
    await rebaseContinue();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function menuRebaseAbort(ev: Event) {
  closeDetails(ev);
  errorBanner.value = "";
  try {
    await rebaseAbort();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function menuCherryPickContinue(ev: Event) {
  closeDetails(ev);
  errorBanner.value = "";
  try {
    await cherryPickContinue();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function menuCherryPickAbort(ev: Event) {
  closeDetails(ev);
  errorBanner.value = "";
  try {
    await cherryPickAbort();
  } catch (e) {
    errorBanner.value = String(e);
  }
}

async function menuMergeAbort(ev: Event) {
  closeDetails(ev);
  errorBanner.value = "";
  try {
    await mergeAbort();
  } catch (e) {
    errorBanner.value = String(e);
  }
}
</script>

<template>
  <nav
    class="app-no-drag flex min-w-0 items-center gap-0.5 text-[13px]"
    :aria-label="t('gk.menuBarAria')"
  >
    <details class="gk-menu" @toggle="onMenuToggle">
      <summary class="gk-menu-summary">{{ t("menu.file") }}</summary>
      <div class="gk-menu-panel" role="menu">
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuNewTab($event)">
          {{ t("menu.fileNewTab") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuOpenRepo($event)">
          {{ t("menu.fileOpenRepo") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuClone($event)">
          {{ t("menu.fileClone") }}
        </button>
        <div class="gk-menu-sep" role="separator" />
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuCloseTab($event)">
          {{ t("menu.fileCloseTab") }}
        </button>
        <div class="gk-menu-sep" role="separator" />
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuPreferences($event)">
          {{ t("menu.preferences") }}
        </button>
        <div class="gk-menu-sep" role="separator" />
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuQuit($event)">
          {{ t("menu.fileExit") }}
        </button>
      </div>
    </details>

    <details class="gk-menu" @toggle="onMenuToggle">
      <summary class="gk-menu-summary">{{ t("menu.view") }}</summary>
      <div class="gk-menu-panel" role="menu">
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuToggleLeft($event)">
          {{ showLeftPanel ? t("menu.viewHideLeft") : t("menu.viewShowLeft") }}
        </button>
        <div class="gk-menu-sep" role="separator" />
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuFocusChanges($event)">
          {{ t("menu.viewFocusChanges") }}
        </button>
      </div>
    </details>

    <details class="gk-menu" @toggle="onMenuToggle">
      <summary class="gk-menu-summary">{{ t("menu.repository") }}</summary>
      <div class="gk-menu-panel" role="menu">
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuNewBranch($event)">
          {{ t("menu.repositoryNewBranch") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuUndo($event)">
          {{ t("menu.repositoryUndo") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuRedo($event)">
          {{ t("menu.repositoryRedo") }}
        </button>
        <div class="gk-menu-sep" role="separator" />
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuRemote($event, 'fetch')">
          {{ t("gk.fetch") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuRemote($event, 'pull')">
          {{ t("gk.pull") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuRemote($event, 'push')">
          {{ t("gk.push") }}
        </button>
        <div class="gk-menu-sep" role="separator" />
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuRebaseContinue($event)">
          {{ t("menu.repositoryRebaseContinue") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuRebaseAbort($event)">
          {{ t("menu.repositoryRebaseAbort") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuCherryPickContinue($event)">
          {{ t("menu.repositoryCherryPickContinue") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuCherryPickAbort($event)">
          {{ t("menu.repositoryCherryPickAbort") }}
        </button>
        <button type="button" role="menuitem" class="gk-menu-item" @click="menuMergeAbort($event)">
          {{ t("menu.repositoryMergeAbort") }}
        </button>
      </div>
    </details>
  </nav>
</template>

<style scoped>
.gk-menu {
  position: relative;
}

.gk-menu-summary {
  list-style: none;
  cursor: default;
  border-radius: 4px;
  padding: 2px 10px;
  color: rgb(63 63 70);
  user-select: none;
}

.dark .gk-menu-summary {
  color: rgb(212 212 216);
}

.gk-menu-summary::-webkit-details-marker {
  display: none;
}

.gk-menu[open] .gk-menu-summary {
  background: rgb(244 244 245);
}

.dark .gk-menu[open] .gk-menu-summary {
  background: rgba(255, 255, 255, 0.08);
}

.gk-menu-summary:hover {
  background: rgb(244 244 245);
}

.dark .gk-menu-summary:hover {
  background: rgba(255, 255, 255, 0.06);
}

.gk-menu-panel {
  position: absolute;
  left: 0;
  top: 100%;
  z-index: 50;
  margin-top: 2px;
  min-width: 220px;
  border-radius: 6px;
  border: 1px solid rgb(228 228 231);
  background: white;
  padding: 4px 0;
  box-shadow:
    0 10px 15px -3px rgb(0 0 0 / 0.08),
    0 4px 6px -4px rgb(0 0 0 / 0.08);
}

.dark .gk-menu-panel {
  border-color: rgba(255, 255, 255, 0.1);
  background: #252a33;
  box-shadow:
    0 10px 15px -3px rgb(0 0 0 / 0.35),
    0 4px 6px -4px rgb(0 0 0 / 0.25);
}

.gk-menu-item {
  display: block;
  width: 100%;
  text-align: left;
  padding: 6px 12px;
  font-size: 13px;
  color: rgb(24 24 27);
}

.dark .gk-menu-item {
  color: rgb(228 228 231);
}

.gk-menu-item:hover {
  background: rgb(244 244 245);
}

.dark .gk-menu-item:hover {
  background: rgba(255, 255, 255, 0.06);
}

.gk-menu-sep {
  margin: 4px 0;
  height: 1px;
  background: rgb(228 228 231);
}

.dark .gk-menu-sep {
  background: rgba(255, 255, 255, 0.1);
}
</style>
