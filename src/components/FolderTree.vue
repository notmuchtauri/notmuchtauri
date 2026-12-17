<script setup lang="ts">
import type { FolderNode } from '../types';
import FolderItem from './FolderItem.vue';

const props = defineProps<{
  nodes: FolderNode[];
  selectedPath: string | null;
  /** Non lus par chemin absolu de dossier. */
  counts?: Record<string, number>;
}>();

const emit = defineEmits(['folder-selected']);

function selectFolder(path: string) {
  emit('folder-selected', path);
}
</script>

<template>
  <div class="flex flex-col py-2">
    <div v-for="node in nodes" :key="node.path" class="pl-1">
      <FolderItem
        :node="node"
        :selected-path="selectedPath"
        :counts="counts"
        @select="selectFolder"
      />
    </div>
  </div>
</template>
