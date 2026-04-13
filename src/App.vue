<script setup lang="ts">
import { onMounted } from "vue";
import AppShell from "./components/AppShell.vue";
import { useTheme } from "./composables/useTheme";
import { loadUserProfile } from "./stores/userProfile";

const { initTheme } = useTheme();

onMounted(() => {
  initTheme();
  void loadUserProfile();
});
</script>

<template>
  <AppShell />
</template>
