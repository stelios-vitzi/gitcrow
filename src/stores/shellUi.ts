import { ref } from "vue";

export const showLeftPanel = ref(true);
export const showBottomStaging = ref(true);
export const cloneDialogOpen = ref(false);
export const userPrefsOpen = ref(false);

/** Bottom panel: HEAD file explorer vs staging/changes. */
export type BottomWorkspaceTab = "files" | "changes";
export const bottomWorkspaceTab = ref<BottomWorkspaceTab>("changes");

/** List vs tree for HEAD files (bottom Files tab). */
export const filesViewMode = ref<"list" | "tree">("tree");

/** List vs tree for changed files (bottom Changes tab + synced). */
export const changesViewMode = ref<"list" | "tree">("list");

export function focusChangesNav() {
  bottomWorkspaceTab.value = "changes";
  showBottomStaging.value = true;
}

export function focusFilesNav() {
  bottomWorkspaceTab.value = "files";
  showBottomStaging.value = true;
}
