import { reactive, ref } from "vue";

export const showLeftPanel = ref(true);

/** Left panel: working tree vs commit graph workspace. */
export const leftPanelWorkspace = ref<"localChanges" | "commitGraph">("localChanges");

/** Bottom section under commit graph: details / per-file changes / tree at revision. */
export const commitInspectorTab = ref<"commit" | "changes" | "tree">("commit");

/** Clone repository modal (`GkCloneDialog`). */
export const shellModals = reactive({
  clone: false,
  gitCommands: false,
});

/** Flat list vs folder tree for working + staged change lists (local changes workspace). */
export const changesViewMode = ref<"list" | "tree">("list");

export function focusChangesNav() {
  leftPanelWorkspace.value = "localChanges";
}
