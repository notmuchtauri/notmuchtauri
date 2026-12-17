<template>
  <div class="h-full overflow-y-auto bg-white dark:bg-zinc-950 text-sm" data-outbox>
    <div class="max-w-3xl mx-auto px-6 py-5">
      <div class="flex items-center justify-between mb-2">
        <h2 class="text-lg font-semibold text-gray-800 dark:text-zinc-100">
          📤 Envoi en attente <span class="font-normal text-gray-500 dark:text-zinc-400">({{ entries.length }})</span>
        </h2>
        <button v-if="entries.some(e => !e.stopped)" type="button" :disabled="busy !== null"
          class="px-3 py-1.5 text-xs rounded-md border border-blue-200 text-blue-700 bg-blue-50 hover:bg-blue-100 disabled:opacity-60 dark:border-blue-800 dark:text-blue-300 dark:bg-blue-900/30 dark:hover:bg-blue-900/50"
          @click="sendNow(null)">
          {{ busy === '*' ? 'Envoi…' : 'Tout envoyer maintenant' }}
        </button>
      </div>
      <p class="text-xs text-gray-500 mb-4 dark:text-zinc-400">
        Messages que msmtp n'a pas pu envoyer (réseau ou serveur indisponible).
        Nouvel essai automatique toutes les 2 minutes et après chaque synchronisation.
      </p>

      <p v-if="error" class="mb-3 text-red-600 dark:text-red-400">{{ error }}</p>
      <p v-if="notice" class="mb-3 text-green-700 dark:text-green-400">{{ notice }}</p>
      <p v-if="!entries.length" class="text-gray-500 dark:text-zinc-400">Aucun message en attente.</p>

      <ul class="space-y-2">
        <li v-for="entry in entries" :key="entry.id" data-outbox-entry
          class="p-3 rounded-md border" :class="entry.stopped ? 'border-red-200 bg-red-50/50 dark:bg-red-900/10 dark:border-red-800' : 'border-gray-200 dark:border-zinc-700'">
          <div class="flex items-start gap-3">
            <div class="flex-1 min-w-0">
              <div class="font-medium text-gray-800 dark:text-zinc-100 truncate">{{ entry.subject || '(sans objet)' }}</div>
              <div class="text-xs text-gray-600 dark:text-zinc-400 truncate">À : {{ entry.recipients.join(', ') }}</div>
              <div class="text-xs text-gray-500 mt-1 dark:text-zinc-400">
                Créé {{ when(entry.created) }} · {{ entry.attempts }} essai{{ entry.attempts > 1 ? 's' : '' }}<template v-if="entry.lastAttempt">, dernier {{ when(entry.lastAttempt) }}</template>
              </div>
              <div v-if="entry.stopped" class="text-xs text-red-700 dark:text-red-400 mt-1">Échec définitif, plus de nouvel essai automatique : {{ entry.lastError }}</div>
              <div v-else-if="entry.lastError" class="text-xs text-amber-800 dark:text-amber-400 mt-1">{{ entry.lastError }}</div>
            </div>
            <div class="shrink-0 flex flex-col gap-1 items-end text-xs">
              <button type="button" class="px-2 py-1 rounded border border-gray-300 hover:bg-gray-100 dark:hover:bg-zinc-800 disabled:opacity-50 dark:border-zinc-700"
                :disabled="busy !== null" @click="sendNow(entry.id)">
                {{ busy === entry.id ? 'Envoi…' : 'Envoyer maintenant' }}
              </button>
              <template v-if="confirming === entry.id">
                <span class="text-red-700 dark:text-red-300">Supprimer sans l'envoyer ?</span>
                <span class="flex gap-1">
                  <button type="button" class="px-2 py-1 rounded bg-red-600 text-white" @click="cancel(entry.id)">Supprimer</button>
                  <button type="button" class="px-2 py-1 rounded border border-gray-300 dark:border-zinc-700" @click="confirming = null">Non</button>
                </span>
              </template>
              <button v-else type="button" class="px-2 py-1 text-gray-500 hover:text-red-600 dark:text-zinc-400" :disabled="busy !== null"
                @click="confirming = entry.id">Annuler l'envoi…</button>
            </div>
          </div>
        </li>
      </ul>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { OutboxEntry } from '../types'

const entries = ref<OutboxEntry[]>([])
/** Entry being sent, '*' for all. */
const busy = ref<string | null>(null)
const confirming = ref<string | null>(null)
const error = ref('')
const notice = ref('')

const dateFormat = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' })
const when = (seconds: number) => dateFormat.format(new Date(seconds * 1000))

async function load() {
  try {
    entries.value = await invoke<OutboxEntry[]>('outbox_list')
  } catch (e) {
    error.value = String(e)
  }
}

async function sendNow(id: string | null) {
  busy.value = id ?? '*'
  error.value = ''
  notice.value = ''
  try {
    const report = await invoke<{ sent: number; waiting: number; stopped: number }>('outbox_send_now', { id })
    notice.value = report.sent
      ? `${report.sent} message${report.sent > 1 ? 's' : ''} envoyé${report.sent > 1 ? 's' : ''}.`
      : "Toujours impossible d'envoyer : voir l'erreur du message."
    await load()
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = null
  }
}

async function cancel(id: string) {
  confirming.value = null
  try {
    await invoke('outbox_cancel', { id })
    notice.value = 'Message supprimé de la boîte d\'envoi.'
    await load()
  } catch (e) {
    error.value = String(e)
  }
}

let unlisten: UnlistenFn | null = null
onMounted(async () => {
  await load()
  unlisten = await listen('outbox-changed', load)
})
onUnmounted(() => unlisten?.())
</script>
