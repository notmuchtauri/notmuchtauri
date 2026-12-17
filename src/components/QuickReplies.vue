<template>
  <div class="mt-4 pt-3 border-t border-gray-100 dark:border-zinc-800" data-quick-replies>
    <button v-if="!replies.length" type="button" :disabled="loading"
      class="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-md border border-purple-200 text-purple-700 bg-purple-50 hover:bg-purple-100 disabled:opacity-60 dark:bg-purple-950/30 dark:border-purple-900 dark:text-purple-300 dark:hover:bg-purple-900/50"
      title="Envoie ce message au modèle d'IA configuré pour proposer 3 réponses courtes"
      @click="suggest">
      <span aria-hidden="true">✨</span>
      {{ loading ? 'Génération des réponses…' : 'Suggérer des réponses' }}
    </button>

    <div v-else class="flex flex-wrap items-center gap-2">
      <span class="text-xs text-gray-500 dark:text-zinc-400">Répondre :</span>
      <button v-for="text in replies" :key="text" type="button"
        class="max-w-full text-left px-3 py-1.5 text-sm rounded-full border border-purple-200 bg-white text-gray-800 hover:bg-purple-50 hover:border-purple-300 dark:bg-zinc-900 dark:text-zinc-200 dark:border-zinc-700 dark:hover:bg-purple-900/50"
        title="Ouvre une réponse pré-remplie, à relire avant envoi"
        @click="emit('pick', text)">
        {{ text }}
      </button>
      <button type="button" class="text-xs text-gray-500 hover:text-gray-600 dark:text-zinc-400" title="Proposer d'autres réponses"
        :disabled="loading" @click="suggest">{{ loading ? '…' : '↻' }}</button>
    </div>

    <p v-if="error" class="mt-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
  </div>
</template>

<script setup lang="ts">
import { ref, type PropType } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { MessageDto } from '../types'

const props = defineProps({
  message: { type: Object as PropType<MessageDto>, required: true },
})
const emit = defineEmits<{ (e: 'pick', text: string): void }>()

const replies = ref<string[]>([])
const loading = ref(false)
const error = ref('')

function messageText(m: MessageDto): string {
  if (m.textBody?.trim()) return m.textBody
  if (!m.htmlBody) return ''
  const doc = new DOMParser().parseFromString(m.htmlBody, 'text/html')
  return doc.body.textContent || ''
}

async function suggest() {
  loading.value = true
  error.value = ''
  try {
    const m = props.message
    const context = `De : ${m.from}\nÀ : ${m.to}\nDate : ${m.date}\nObjet : ${m.subject}\n\n${messageText(m)}`
    replies.value = await invoke<string[]>('suggest_quick_replies', { context })
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}
</script>
