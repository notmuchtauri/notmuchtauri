<template>
  <div class="px-3 py-2 border-b border-gray-200 dark:border-zinc-800 bg-red-50/40 dark:bg-zinc-900 flex flex-wrap items-center gap-2 text-xs text-gray-700 dark:text-zinc-300" data-trash-empty>
    <span>Messages supprimés, récupérables tant que la corbeille n'est pas vidée.</span>
    <button type="button" :disabled="busy"
      class="ml-auto px-2 py-1 rounded border border-red-300 text-red-700 hover:bg-red-100 disabled:opacity-50 dark:border-red-800 dark:text-red-300 dark:hover:bg-red-900/30"
      data-trash-empty-run @click="run">{{ busy ? 'Suppression…' : 'Vider la corbeille…' }}</button>
    <span v-if="message" class="w-full" :class="error ? 'text-red-600 dark:text-red-400' : 'text-green-700 dark:text-green-400'" data-trash-empty-message>{{ message }}</span>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { ask } from '@tauri-apps/plugin-dialog'

interface EmptyReport { messages: number; files: number; errors: string[] }

const emit = defineEmits<{ (e: 'done'): void }>()
const busy = ref(false)
const message = ref('')
const error = ref(false)

const plural = (n: number, word: string) => `${n} ${word}${n > 1 ? 's' : ''}`

async function run() {
  busy.value = true
  message.value = ''
  error.value = false
  try {
    const count = await invoke<number>('trash_count')
    if (!count) {
      message.value = 'La corbeille est vide.'
      return
    }
    const ok = await ask(
      `${plural(count, 'message')} ${count > 1 ? 'seront supprimés' : 'sera supprimé'} définitivement, avec toutes ${count > 1 ? 'leurs copies' : 'ses copies'} dans les dossiers.\n\n`
        + 'Cette action est irréversible. La suppression sera reportée sur le serveur à la prochaine synchronisation.',
      { title: 'Vider la corbeille', kind: 'warning', okLabel: 'Supprimer définitivement', cancelLabel: 'Annuler' },
    )
    if (!ok) return
    const r = await invoke<EmptyReport>('trash_empty')
    message.value = `${plural(r.messages, 'message')} ${r.messages > 1 ? 'supprimés' : 'supprimé'} définitivement (${plural(r.files, 'fichier')}).`
    if (r.errors.length) {
      error.value = true
      message.value += ` ${plural(r.errors.length, 'problème')} : ${r.errors.slice(0, 3).join(' ; ')}${r.errors.length > 3 ? '…' : ''}`
    }
    emit('done')
  } catch (e) {
    error.value = true
    message.value = String(e)
  } finally {
    busy.value = false
  }
}
</script>
