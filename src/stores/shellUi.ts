import { ref } from "vue";

/** Left rail section (GitKraken-style). */
export type LeftNavTab = "branches" | "files" | "changes";

export const showLeftPanel = ref(true);
export const showBottomStaging = ref(true);
export const leftNavTab = ref<LeftNavTab>("branches");
export const cloneDialogOpen = ref(false);

export function focusChangesNav() {
  leftNavTab.value = "changes";
  showLeftPanel.value = true;
}
