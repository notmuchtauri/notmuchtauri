<template>
  <div class="h-full overflow-y-auto bg-white dark:bg-zinc-950 text-sm" data-inbox-summary>
    <div class="max-w-3xl mx-auto px-6 py-5">
      <div class="flex items-center justify-between mb-4">
        <h2 class="text-lg font-semibold text-gray-800 dark:text-zinc-100">
          ✨ Résumé des fils non lus
          <span v-if="threads.length" class="font-normal text-gray-500 dark:text-zinc-400">({{ threads.length }}{{ truncated ? ' premiers' : '' }})</span>
        </h2>
        <button v-if="threads.length" type="button" :disabled="running"
          class="px-3 py-1.5 text-xs rounded-md border border-purple-200 text-purple-700 bg-purple-50 hover:bg-purple-100 disabled:opacity-60 dark:border-purple-800 dark:text-purple-300 dark:bg-purple-900/30 dark:hover:bg-purple-900/50"
          title="Refaire le résumé de tous les fils" @click="summarizeAll">
          Relancer
        </button>
      </div>

      <p v-if="!threads.length" class="text-gray-500 dark:text-zinc-400">Aucun fil non lu dans cette liste.</p>
      <div v-else-if="running" class="mb-4" data-summary-progress>
        <p class="text-gray-500 mb-1 dark:text-zinc-400">Résumé en cours : {{ batchesDone }} lot{{ batchesDone > 1 ? 's' : '' }} sur {{ batchesTotal }}…</p>
        <div class="h-1 rounded bg-gray-100 dark:bg-zinc-800 overflow-hidden">
          <div class="h-full bg-purple-400 transition-all" :style="{ width: `${(100 * batchesDone) / Math.max(batchesTotal, 1)}%` }" />
        </div>
      </div>

      <div class="space-y-5">
        <section v-for="group in groups" :key="group.priority">
          <h3 class="text-xs font-semibold uppercase tracking-wider mb-2" :class="group.color">{{ group.label }}</h3>
          <ul class="space-y-1">
            <li v-for="item in group.items" :key="item.id">
              <button type="button"
                class="w-full text-left px-3 py-2 rounded-md hover:bg-gray-100 dark:hover:bg-zinc-800 flex gap-2"
                :class="{ 'opacity-60': opened.has(item.id) }"
                title="Ouvrir le fil dans un onglet (ce résumé reste ouvert)"
                @click="open(item.id)">
                <span class="w-4 shrink-0 text-green-600 dark:text-green-400">{{ opened.has(item.id) ? '✓' : '' }}</span>
                <span class="min-w-0">
                  <span class="block font-medium text-gray-800 dark:text-zinc-100 truncate">{{ subjectOf(item.id) }}</span>
                  <span class="block text-gray-600 dark:text-zinc-400">{{ item.summary }}</span>
                </span>
              </button>
            </li>
          </ul>
        </section>

        <div v-if="!running && unsummarized.length" class="rounded-md border border-amber-200 bg-amber-50 dark:bg-amber-900/20 dark:border-amber-800 px-3 py-2" data-summary-missing>
          <div class="flex items-center justify-between gap-3">
            <p class="text-xs text-amber-800 dark:text-amber-200">
              Non résumés ({{ unsummarized.length }}) : {{ unsummarized.map(subjectOf).join(' · ') }}
            </p>
            <button type="button"
              class="shrink-0 px-2 py-1 text-xs rounded border border-amber-300 text-amber-800 bg-white dark:bg-zinc-900 hover:bg-amber-100 dark:border-amber-800 dark:text-amber-300 dark:hover:bg-amber-900/50"
              title="Relancer l'IA sur ces fils seulement" @click="retryMissing">
              Réessayer
            </button>
          </div>
          <p v-for="e in errorMessages" :key="e" class="mt-1 text-xs text-red-600 dark:text-red-400">{{ e }}</p>
        </div>

        <p v-if="generatedAt && !running" class="text-xs text-gray-500 dark:text-zinc-400">Résumé généré à {{ generatedAt }}.</p>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { Message } from '../types'

const MAX_THREADS = 30
/** Threads per AI request: short requests stay far from the backend's 120 s timeout. */
const BATCH_SIZE = 6
/** Requests sent at the same time. */
const PARALLEL = 3

const props = defineProps<{ messages: Message[] }>()
const emit = defineEmits<{ (e: 'open', threadId: string): void }>()

interface ThreadSummary { id: string; summary: string; priority: 'high' | 'normal' | 'low' }

const opened = ref(new Set<string>())
const generatedAt = ref('')
const unread = computed(() => props.messages.filter(m => m.tags.includes('unread')))
const threads = computed(() => unread.value.slice(0, MAX_THREADS))
const truncated = computed(() => unread.value.length > MAX_THREADS)

const summaries = ref(new Map<string, ThreadSummary>())
/** Threads of a failed request, with its error. */
const failed = ref(new Map<string, string>())
const running = ref(false)
const batchesDone = ref(0)
const batchesTotal = ref(0)

const position = (id: string) => threads.value.findIndex(m => m.id === id)
const subjectOf = (id: string) => threads.value.find(m => m.id === id)?.subject || '(sans objet)'

/** Threads with no summary after a run: their request failed or the AI skipped them. */
const unsummarized = computed(() =>
  generatedAt.value ? threads.value.map(m => m.id).filter(id => !summaries.value.has(id)) : [])
const errorMessages = computed(() => [...new Set(failed.value.values())])

const GROUPS = [
  { priority: 'high', label: 'Priorité haute', color: 'text-red-600' },
  { priority: 'normal', label: 'Normale', color: 'text-blue-600' },
  { priority: 'low', label: 'Basse', color: 'text-gray-500' },
] as const
const groups = computed(() =>
  GROUPS.map(g => ({
    ...g,
    items: [...summaries.value.values()]
      .filter(s => s.priority === g.priority)
      .sort((a, b) => position(a.id) - position(b.id)),
  })).filter(g => g.items.length))

function today(): string {
  return new Intl.DateTimeFormat('fr-FR', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }).format(new Date())
}

function open(id: string) {
  opened.value = new Set([...opened.value, id])
  emit('open', id)
}

async function summarizeBatch(ids: string[], day: string) {
  try {
    const result = await invoke<ThreadSummary[]>('summarize_threads', { threadIds: ids, today: day })
    const next = new Map(summaries.value)
    result.forEach(s => next.set(s.id, s))
    summaries.value = next
    const nextFailed = new Map(failed.value)
    ids.forEach(id => nextFailed.delete(id))
    failed.value = nextFailed
  } catch (e) {
    const nextFailed = new Map(failed.value)
    ids.forEach(id => nextFailed.set(id, String(e)))
    failed.value = nextFailed
  } finally {
    batchesDone.value++
  }
}

/** Summarizes `ids` in batches, PARALLEL requests at a time; results show as they arrive. */
async function run(ids: string[]) {
  if (!ids.length || running.value) return
  const batches: string[][] = []
  for (let i = 0; i < ids.length; i += BATCH_SIZE) batches.push(ids.slice(i, i + BATCH_SIZE))
  running.value = true
  batchesDone.value = 0
  batchesTotal.value = batches.length
  const day = today()
  const queue = [...batches]
  const worker = async () => {
    for (let batch = queue.shift(); batch; batch = queue.shift()) await summarizeBatch(batch, day)
  }
  await Promise.all(Array.from({ length: Math.min(PARALLEL, batches.length) }, worker))
  generatedAt.value = new Intl.DateTimeFormat('fr-FR', { hour: '2-digit', minute: '2-digit' }).format(new Date())
  running.value = false
}

function summarizeAll() {
  summaries.value = new Map()
  failed.value = new Map()
  return run(threads.value.map(m => m.id))
}

function retryMissing() {
  return run(unsummarized.value)
}

onMounted(summarizeAll)
</script>
