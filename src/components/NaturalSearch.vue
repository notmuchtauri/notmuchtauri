<template>
  <div class="mt-2 text-sm" data-natural-search>
    <div class="flex gap-2">
      <input ref="inputRef" v-model="text" @keyup.enter="ask" data-natural-input
        placeholder="Ex. : PDF d'Alice le mois dernier"
        class="w-full px-3 py-2 text-sm border rounded-md bg-violet-50 dark:bg-zinc-900 border-violet-300 dark:border-zinc-700 focus:ring-2 focus:ring-violet-500 outline-none" />
      <button type="button" @click="ask" :disabled="loading || !text.trim()"
        class="px-3 py-2 bg-violet-600 text-white rounded-md hover:bg-violet-700 disabled:opacity-60 whitespace-nowrap">
        {{ loading ? '…' : 'Traduire' }}
      </button>
    </div>
    <p v-if="error" class="mt-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>

    <div v-if="result" class="mt-2 p-2 rounded-md border border-violet-200 bg-violet-50/60 dark:bg-zinc-900 dark:border-violet-800" data-natural-result>
      <label class="block text-xs text-gray-500 mb-1 dark:text-zinc-400">Requête notmuch (modifiable)</label>
      <textarea v-model="query" @keydown.enter.prevent="run" data-natural-query rows="3"
        class="w-full px-2 py-1 font-mono text-xs border rounded resize-y bg-white dark:bg-zinc-950 border-gray-300 dark:border-zinc-700"></textarea>
      <p v-if="result.explanation" class="mt-1 text-xs text-gray-600 dark:text-zinc-400">{{ result.explanation }}</p>
      <p class="mt-1 text-xs" :class="result.error ? 'text-red-600 dark:text-red-400' : 'text-gray-500 dark:text-zinc-400'">
        <template v-if="query !== result.query">Requête modifiée.</template>
        <template v-else-if="result.error">notmuch refuse cette requête : {{ result.error }}</template>
        <template v-else-if="result.count !== null">{{ result.count }} message{{ result.count > 1 ? 's' : '' }}</template>
      </p>
      <div class="mt-2 flex gap-2">
        <button type="button" @click="run" :disabled="!query.trim()" data-natural-run
          class="px-3 py-1 text-xs bg-blue-600 text-white rounded hover:bg-blue-700 disabled:opacity-60">Rechercher</button>
        <button type="button" @click="result = null" class="px-3 py-1 text-xs border border-gray-300 rounded dark:border-zinc-700">Fermer</button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

interface NaturalSearchResult {
  query: string
  explanation: string
  count: number | null
  error: string | null
}

const emit = defineEmits<{ (e: 'run', query: string): void }>()

const text = ref('')
const query = ref('')
const result = ref<NaturalSearchResult | null>(null)
const loading = ref(false)
const error = ref('')
const inputRef = ref<HTMLInputElement | null>(null)

onMounted(() => inputRef.value?.focus())

function today() {
  const d = new Date()
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

async function ask() {
  if (!text.value.trim() || loading.value) return
  loading.value = true
  error.value = ''
  result.value = null
  try {
    result.value = await invoke<NaturalSearchResult>('natural_search', { text: text.value, today: today() })
    query.value = result.value.query
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

/** Runs only the query the user has seen (and possibly edited). */
function run() {
  const q = query.value.replace(/\s+/g, ' ').trim()
  if (q) emit('run', q)
}
</script>
