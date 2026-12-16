<template>
  <div class="h-full overflow-y-auto bg-white dark:bg-zinc-950 text-sm" data-inbox-summary>
    <div class="max-w-3xl mx-auto px-6 py-5">
      <div class="flex items-center justify-between mb-4">
        <h2 class="text-lg font-semibold text-gray-800 dark:text-zinc-100">
          ✨ Résumé des fils non lus
          <span v-if="threads.length" class="font-normal text-gray-500">({{ threads.length }}{{ truncated ? ' premiers' : '' }})</span>
        </h2>
        <button v-if="threads.length" type="button" :disabled="loading"
          class="px-3 py-1.5 text-xs rounded-md border border-purple-200 text-purple-700 bg-purple-50 hover:bg-purple-100 disabled:opacity-60"
          title="Refaire le résumé des mêmes fils" @click="summarize">
          {{ loading ? 'Résumé en cours…' : 'Relancer' }}
        </button>
      </div>

      <p v-if="!threads.length" class="text-gray-500">Aucun fil non lu dans cette liste.</p>
      <p v-else-if="loading" class="text-gray-500">Lecture et résumé de {{ threads.length }} fil{{ threads.length > 1 ? 's' : '' }}…</p>
      <p v-else-if="error" class="text-red-600">{{ error }}</p>

      <div v-if="!loading" class="space-y-5">
        <section v-for="group in groups" :key="group.priority">
          <h3 class="text-xs font-semibold uppercase tracking-wider mb-2" :class="group.color">{{ group.label }}</h3>
          <ul class="space-y-1">
            <li v-for="item in group.items" :key="item.id">
              <button type="button"
                class="w-full text-left px-3 py-2 rounded-md hover:bg-gray-100 dark:hover:bg-zinc-800 flex gap-2"
                :class="{ 'opacity-60': opened.has(item.id) }"
                title="Ouvrir le fil dans un onglet (ce résumé reste ouvert)"
                @click="open(item.id)">
                <span class="w-4 shrink-0 text-green-600">{{ opened.has(item.id) ? '✓' : '' }}</span>
                <span class="min-w-0">
                  <span class="block font-medium text-gray-800 dark:text-zinc-100 truncate">{{ subjectOf(item.id) }}</span>
                  <span class="block text-gray-600 dark:text-zinc-400">{{ item.summary }}</span>
                </span>
              </button>
            </li>
          </ul>
        </section>

        <p v-if="missing.length" class="text-xs text-gray-500">
          Non résumés : {{ missing.map(subjectOf).join(' · ') }}
        </p>
        <p v-if="generatedAt" class="text-xs text-gray-400">Résumé généré à {{ generatedAt }}.</p>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { Message } from '../types'

const MAX_THREADS = 30

const props = defineProps<{ messages: Message[] }>()
const emit = defineEmits<{ (e: 'open', threadId: string): void }>()

interface ThreadSummary { id: string; summary: string; priority: 'high' | 'normal' | 'low' }

const opened = ref(new Set<string>())
const generatedAt = ref('')
const unread = computed(() => props.messages.filter(m => m.tags.includes('unread')))
const threads = computed(() => unread.value.slice(0, MAX_THREADS))
const truncated = computed(() => unread.value.length > MAX_THREADS)
const summaries = ref<ThreadSummary[]>([])
const loading = ref(false)
const error = ref('')

const subjectOf = (id: string) => threads.value.find(m => m.id === id)?.subject || '(sans objet)'
const missing = computed(() =>
  summaries.value.length ? threads.value.map(m => m.id).filter(id => !summaries.value.some(s => s.id === id)) : [])

const GROUPS = [
  { priority: 'high', label: 'Priorité haute', color: 'text-red-600' },
  { priority: 'normal', label: 'Normale', color: 'text-blue-600' },
  { priority: 'low', label: 'Basse', color: 'text-gray-500' },
] as const
const groups = computed(() =>
  GROUPS.map(g => ({ ...g, items: summaries.value.filter(s => s.priority === g.priority) })).filter(g => g.items.length))

function today(): string {
  const d = new Date()
  return new Intl.DateTimeFormat('fr-FR', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }).format(d)
}

function open(id: string) {
  opened.value = new Set([...opened.value, id])
  emit('open', id)
}

async function summarize() {
  if (!threads.value.length) return
  loading.value = true
  error.value = ''
  try {
    summaries.value = await invoke<ThreadSummary[]>('summarize_threads', {
      threadIds: threads.value.map(m => m.id),
      today: today(),
    })
    generatedAt.value = new Intl.DateTimeFormat('fr-FR', { hour: '2-digit', minute: '2-digit' }).format(new Date())
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

onMounted(summarize)
</script>
