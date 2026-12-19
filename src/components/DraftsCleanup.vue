<template>
  <div class="px-3 py-2 border-b border-gray-200 dark:border-zinc-800 bg-amber-50/50 dark:bg-zinc-900 flex flex-wrap items-center gap-2 text-xs text-gray-700 dark:text-zinc-300" data-drafts-cleanup>
    <label class="flex items-center gap-1">
      Brouillons de plus de
      <input v-model.number="days" type="number" min="1" max="3650" class="w-16 px-1 py-0.5 rounded border border-gray-300 bg-white dark:bg-zinc-800 dark:border-zinc-700"
        aria-label="Nombre de jours" data-drafts-cleanup-days />
      jours
    </label>
    <button type="button" :disabled="busy || !validDays"
      class="px-2 py-1 rounded border border-gray-300 hover:bg-red-50 hover:text-red-700 hover:border-red-300 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-red-900/30 dark:hover:text-red-300"
      data-drafts-cleanup-run @click="run">{{ busy ? 'Recherche…' : 'Mettre à la corbeille…' }}</button>
    <span v-if="message" :class="error ? 'text-red-600 dark:text-red-400' : 'text-green-700 dark:text-green-400'" data-drafts-cleanup-message>{{ message }}</span>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { ask } from '@tauri-apps/plugin-dialog'
import type { OldDrafts } from '../types'

const props = defineProps<{
  /** Brouillons ouverts dans un onglet de rédaction : jamais touchés. */
  openDraftIds: string[]
  /** Valeur du réglage de nettoyage automatique, si elle existe. */
  defaultDays?: number | null
}>()
const emit = defineEmits<{ (e: 'done', count: number): void }>()

const days = ref<number>(props.defaultDays && props.defaultDays > 0 ? props.defaultDays : 30)
watch(() => props.defaultDays, d => { if (d && d > 0) days.value = d })
const validDays = computed(() => Number.isInteger(days.value) && days.value >= 1)
const busy = ref(false)
const message = ref('')
const error = ref(false)

const plural = (n: number, word: string) => `${n} ${word}${n > 1 ? 's' : ''}`

async function run() {
  if (!validDays.value) return
  busy.value = true
  message.value = ''
  error.value = false
  try {
    const keep = props.openDraftIds
    const preview = await invoke<OldDrafts>('drafts_old_preview', { days: days.value, keep })
    if (!preview.count) {
      message.value = `Aucun brouillon de plus de ${plural(days.value, 'jour')}.`
      return
    }
    const oldest = preview.oldest ? `, le plus ancien du ${new Date(preview.oldest * 1000).toLocaleDateString('fr-FR')}` : ''
    const ok = await ask(
      `${plural(preview.count, 'brouillon')} non modifié${preview.count > 1 ? 's' : ''} depuis plus de ${plural(days.value, 'jour')}${oldest}.\n\n`
        + `${preview.count > 1 ? 'Les' : 'Le'} mettre à la corbeille ? ${preview.count > 1 ? 'Ils restent récupérables' : 'Il reste récupérable'} depuis la corbeille.`,
      { title: 'Nettoyer les brouillons', kind: 'warning', okLabel: 'Mettre à la corbeille', cancelLabel: 'Annuler' },
    )
    if (!ok) return
    const n = await invoke<number>('drafts_trash_old', { days: days.value, keep })
    message.value = `${plural(n, 'brouillon')} mis à la corbeille.`
    emit('done', n)
  } catch (e) {
    error.value = true
    message.value = String(e)
  } finally {
    busy.value = false
  }
}
</script>
