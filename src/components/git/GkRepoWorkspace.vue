<script setup lang="ts">
import { leftPanelWorkspace } from "../../stores/shellUi";
import GkCommitGraphWorkspace from "./GkCommitGraphWorkspace.vue";
import GkLocalChangesView from "./GkLocalChangesView.vue";
</script>

<template>
  <GkLocalChangesView v-if="leftPanelWorkspace === 'localChanges'" />
  <GkCommitGraphWorkspace v-else />
</template>
