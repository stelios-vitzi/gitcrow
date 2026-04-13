import { ref } from "vue";

export const windowPrefsModalOpen = ref(false);

export function openWindowPrefsModal() {
  windowPrefsModalOpen.value = true;
}

export function closeWindowPrefsModal() {
  windowPrefsModalOpen.value = false;
}
