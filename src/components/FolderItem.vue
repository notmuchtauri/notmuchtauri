<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import type { FolderNode } from '../types';
import { density } from '../composables/useUiPrefs';

const props = defineProps<{
  node: FolderNode;
  selectedPath: string | null;
  /** Non lus par chemin absolu de dossier. */
  counts?: Record<string, number>;
}>();

const emit = defineEmits(['select'])

// --- Non lus : le dossier lui-même, et tout son sous-arbre (affiché replié) ---
const ownUnread = computed(() => props.counts?.[props.node.path] ?? 0)
const subtreeUnread = computed(() => {
  let total = 0
  const walk = (n: FolderNode) => { total += props.counts?.[n.path] ?? 0; n.children?.forEach(walk) }
  walk(props.node)
  return total
})

// --- Logique d'Expansion ---
// Rétracté par défaut, sauf s'il contient le dossier sélectionné.
const isExpanded = ref(false)

const normalize = (p: string) => p.replace(/\/+$/, '')

// Vérifie si le dossier a des sous-dossiers
const hasChildren = computed(() => {
  return props.node.children && props.node.children.length > 0
})

const isSelected = computed(() => {
  return !!props.selectedPath && normalize(props.selectedPath) === normalize(props.node.path)
})

// Le dossier sélectionné peut être défini après le rendu de l'arbre (initApp) :
// on ouvre les ancêtres à chaque changement, sans jamais refermer un dossier.
watch(
  () => props.selectedPath,
  (selected) => {
    if (selected && hasChildren.value
        && normalize(selected).startsWith(normalize(props.node.path) + '/')) {
      isExpanded.value = true
    }
  },
  { immediate: true }
)

// Ouvre ou ferme le dossier au clic sur la flèche
const toggleExpand = () => {
  if (hasChildren.value) {
    isExpanded.value = !isExpanded.value
  }
}

// Ouvre le dossier ET le sélectionne au clic sur le texte
const onSelect = () => {
  emit('select', props.node.path)
  
  // Optionnel : Dé-commentez ces lignes si vous voulez que cliquer sur un dossier
  // l'ouvre automatiquement (en plus de charger ses messages).
   if (hasChildren.value && !isExpanded.value) {
     isExpanded.value = true
   }
}
</script>

<template>
  <div>
    <!-- Ligne principale du dossier -->
    <div 
      @click="onSelect"
      role="treeitem" tabindex="0"
      :aria-selected="isSelected"
      :aria-expanded="hasChildren ? isExpanded : undefined"
      @keydown.enter.prevent="onSelect"
      @keydown.space.prevent="onSelect"
      @keydown.right.prevent="hasChildren && !isExpanded && toggleExpand()"
      @keydown.left.prevent="hasChildren && isExpanded && toggleExpand()"
      class="flex items-center pr-2 pl-1 mx-1 rounded-md cursor-pointer transition-colors group select-none text-sm"
      :class="[density === 'compact' ? 'py-0.5' : 'py-1.5', isSelected ? 'bg-blue-100 text-blue-800 dark:bg-blue-900/40 dark:text-blue-300 font-medium' : 'text-gray-700 dark:text-zinc-300 hover:bg-gray-100 dark:hover:bg-zinc-800']"
    >
      <!-- Bouton Chevron (Clic = Expand/Collapse uniquement) -->
      <!-- Le @click.stop évite de sélectionner le dossier quand on veut juste l'ouvrir -->
      <div 
        class="w-5 h-5 flex items-center justify-center rounded hover:bg-gray-200 dark:hover:bg-zinc-700 transition-colors mr-1"
        @click.stop="toggleExpand"
        :class="hasChildren ? 'cursor-pointer' : 'cursor-default opacity-0'"
      >
        <svg 
          class="w-3.5 h-3.5 text-gray-500 transform transition-transform duration-200 dark:text-zinc-400"
          :class="isExpanded ? 'rotate-90' : ''"
          fill="none" stroke="currentColor" viewBox="0 0 24 24"
        >
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
        </svg>
      </div>

      <!-- Icône de dossier (Optionnelle, pour le look) -->
      <svg class="w-4 h-4 mr-2 opacity-60" :class="isSelected ? 'text-blue-600 dark:text-blue-400' : ''" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z" />
      </svg>

      <!-- Nom du dossier -->
      <!-- Attention: Adaptez 'node.name' avec la propriété exacte de votre objet FolderNode -->
      <span class="truncate flex-1" :class="{ 'font-semibold': ownUnread > 0 }">{{ node.name }}</span>
      <span v-if="ownUnread > 0 && (isExpanded || !hasChildren)" class="ml-2 text-xs font-bold tabular-nums"
        :class="isSelected ? 'text-blue-800 dark:text-blue-200' : 'text-blue-700 dark:text-blue-300'"
        :title="`${ownUnread} non lu${ownUnread > 1 ? 's' : ''}`" data-unread-count>{{ ownUnread }}</span>
      <span v-else-if="hasChildren && !isExpanded && subtreeUnread > 0" class="ml-2 text-xs tabular-nums"
        :class="ownUnread > 0 ? 'font-bold text-blue-700 dark:text-blue-300' : 'text-gray-600 dark:text-zinc-400'"
        :title="`${subtreeUnread} non lu${subtreeUnread > 1 ? 's' : ''} avec les sous-dossiers`" data-unread-count>{{ subtreeUnread }}</span>
    </div>

    <!-- SOUS-DOSSIERS (Récursivité) -->
    <!-- Affiché seulement si ouvert ET possède des enfants -->
    <div v-show="isExpanded" v-if="hasChildren" class="pl-4 mt-0.5">
      <FolderItem
        v-for="child in node.children"
        :key="child.path"
        :node="child"
        :selected-path="selectedPath"
        :counts="counts"
        @select="$emit('select', $event)" 
      />
      <!-- Note: @select="$emit('select', $event)" permet de faire "remonter" l'événement 
           des petits-enfants jusqu'au FolderTree principal -->
    </div>
  </div>
</template>
