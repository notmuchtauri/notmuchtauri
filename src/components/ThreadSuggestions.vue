<template>
  <div class="rounded-lg border border-purple-200 bg-purple-50/50 dark:bg-purple-950/20 dark:border-purple-900 p-3 text-sm" data-thread-suggestions>
    <div class="flex items-center gap-2">
      <button type="button" :disabled="loading"
        class="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-md border border-purple-200 text-purple-700 bg-white hover:bg-purple-100 disabled:opacity-60 dark:bg-zinc-900 dark:border-purple-900 dark:text-purple-300 dark:hover:bg-purple-900/50"
        title="Envoie ce fil au modèle d'IA configuré pour proposer des tags, une tâche et un événement"
        @click="suggest">
        <span aria-hidden="true">✨</span>
        {{ loading ? 'Analyse du fil…' : result ? 'Relancer les suggestions' : 'Suggérer tags et actions' }}
      </button>
      <span v-if="result && isEmpty" class="text-xs text-gray-500 dark:text-zinc-400">Aucune suggestion pour ce fil.</span>
    </div>

    <p v-if="error" class="mt-2 text-xs text-red-600 dark:text-red-400">{{ error }}</p>

    <div v-if="result && !isEmpty" class="mt-3 space-y-2">
      <div v-if="result.tags.length" class="flex flex-wrap items-center gap-2">
        <span class="text-xs text-gray-500 w-16 dark:text-zinc-400">Tags</span>
        <button v-for="t in result.tags" :key="t.tag" type="button"
          :disabled="applied.has(t.tag) || applying === t.tag"
          class="px-2.5 py-1 text-xs rounded-full border transition-colors"
          :class="applied.has(t.tag)
            ? 'bg-green-50 border-green-300 text-green-700 dark:bg-green-900/30 dark:border-green-800 dark:text-green-300'
            : 'bg-white border-purple-200 text-purple-800 hover:bg-purple-100 dark:bg-zinc-900 dark:text-purple-200 dark:border-purple-800 dark:hover:bg-purple-900/50'"
          :title="t.existing ? 'Ajouter ce tag au fil' : 'Créer ce nouveau tag et l\'ajouter au fil'"
          @click="applyTag(t.tag)">
          {{ applied.has(t.tag) ? '✓' : '+' }} {{ t.tag }}
          <span v-if="!t.existing && !applied.has(t.tag)" class="ml-1 text-[10px] uppercase text-purple-500">nouveau</span>
        </button>
      </div>

      <div v-if="result.task" class="flex flex-wrap items-center gap-2">
        <span class="text-xs text-gray-500 w-16 dark:text-zinc-400">Tâche</span>
        <button type="button" :disabled="!canTask"
          class="px-3 py-1 text-xs rounded-md border border-purple-200 bg-white hover:bg-purple-100 disabled:opacity-50 dark:bg-zinc-900 dark:text-zinc-200 dark:border-purple-800 dark:hover:bg-purple-900/50"
          :title="canTask ? 'Ouvre le formulaire de tâche pré-rempli' : 'Adresse Remember The Milk non configurée (Paramètres)'"
          @click="emit('task', { taskName: result.task.title, due: result.task.due ?? undefined })">
          ✅ {{ result.task.title }}<span v-if="result.task.due" class="text-gray-500 dark:text-zinc-400"> — {{ result.task.due }}</span>
        </button>
      </div>

      <div v-if="result.event" class="flex flex-wrap items-center gap-2">
        <span class="text-xs text-gray-500 w-16 dark:text-zinc-400">Événement</span>
        <button type="button"
          class="px-3 py-1 text-xs rounded-md border border-purple-200 bg-white hover:bg-purple-100 dark:bg-zinc-900 dark:text-zinc-200 dark:border-purple-800 dark:hover:bg-purple-900/50"
          title="Ouvre le formulaire d'événement pré-rempli"
          @click="emit('event', { summary: result.event.summary, start: result.event.start, end: result.event.end, location: result.event.location })">
          📅 {{ result.event.summary }} <span class="text-gray-500 dark:text-zinc-400">— {{ eventWhen }}</span>
        </button>
      </div>

      <p v-if="tagError" class="text-xs text-red-600 dark:text-red-400">{{ tagError }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { ThreadSuggestions } from '../types'

const props = defineProps<{
  context: string
  currentTags: string[]
  canTask: boolean
  applyTagFn: (tag: string) => Promise<void>
}>()
const emit = defineEmits<{
  (e: 'task', prefill: { taskName: string; due?: string }): void
  (e: 'event', prefill: { summary: string; start: string; end: string | null; location: string | null }): void
}>()

const result = ref<ThreadSuggestions | null>(null)
const loading = ref(false)
const error = ref('')
const tagError = ref('')
const applying = ref<string | null>(null)
const applied = ref(new Set<string>())

const isEmpty = computed(() => !!result.value && !result.value.tags.length && !result.value.task && !result.value.event)

const eventWhen = computed(() => {
  const e = result.value?.event
  if (!e) return ''
  const fmt = new Intl.DateTimeFormat('fr-FR', { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
  return fmt.format(new Date(e.start))
})

function today(): string {
  const d = new Date()
  const long = new Intl.DateTimeFormat('fr-FR', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }).format(d)
  const iso = new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10)
  return `${long} (${iso})`
}

async function suggest() {
  loading.value = true
  error.value = ''
  tagError.value = ''
  try {
    result.value = await invoke<ThreadSuggestions>('suggest_thread_actions', {
      context: props.context,
      today: today(),
      currentTags: props.currentTags,
    })
    applied.value = new Set()
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

async function applyTag(tag: string) {
  applying.value = tag
  tagError.value = ''
  try {
    await props.applyTagFn(tag)
    applied.value = new Set([...applied.value, tag])
  } catch (e) {
    tagError.value = `Impossible d'ajouter le tag « ${tag} » : ${e}`
  } finally {
    applying.value = null
  }
}
</script>
