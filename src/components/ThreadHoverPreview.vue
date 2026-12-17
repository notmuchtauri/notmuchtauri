<template>
  <div v-if="state.visible && state.msg" id="thread-hover-preview" role="tooltip" data-hover-preview
    class="fixed z-50 pointer-events-none rounded-lg border shadow-lg p-3 text-sm
      bg-white border-gray-200 text-gray-900 dark:bg-zinc-800 dark:border-zinc-700 dark:text-zinc-100"
    :style="{ left: state.left + 'px', top: state.top + 'px', width: width + 'px' }">
    <div class="font-semibold line-clamp-2">{{ state.msg.subject || 'Sans objet' }}</div>
    <div class="text-xs mt-0.5 text-gray-600 dark:text-zinc-400 truncate">{{ state.msg.from }} · {{ state.msg.date }}</div>
    <div v-if="state.loading" class="mt-2 text-xs italic text-gray-600 dark:text-zinc-400">Chargement de l'aperçu…</div>
    <p v-else-if="state.text" class="mt-2 text-xs leading-relaxed line-clamp-5 text-gray-700 dark:text-zinc-300" data-hover-preview-text>{{ state.text }}</p>
    <p v-else class="mt-2 text-xs italic text-gray-600 dark:text-zinc-400">Pas d'aperçu.</p>
    <div v-if="chips.length" class="flex flex-wrap gap-1 mt-2">
      <span v-for="chip in chips" :key="chip.tag"
        class="px-1.5 py-px rounded text-[11px] leading-4"
        :class="chip.list ? 'bg-violet-100 text-violet-800 dark:bg-violet-900/40 dark:text-violet-200' : 'bg-gray-200 text-gray-700 dark:bg-zinc-700 dark:text-zinc-200'">
        {{ chip.label }}
      </span>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { Message } from '../types'
import { visibleTags } from '../utils/listTags'

const props = defineProps<{
  state: { visible: boolean; msg: Message | null; text: string | null; loading: boolean; left: number; top: number }
  width: number
}>()

const chips = computed(() => (props.state.msg ? visibleTags(props.state.msg.tags) : []))
</script>
