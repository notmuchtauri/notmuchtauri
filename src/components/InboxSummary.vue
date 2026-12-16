<template>
  <Teleport to="body">
    <div role="dialog" aria-modal="true" aria-label="Résumé des fils non lus"
      class="fixed inset-0 z-[110] flex items-start justify-center p-4 pt-16 bg-gray-900/40"
      @click.self="emit('close')" @keydown.esc="emit('close')" tabindex="-1" ref="root">
      <div class="w-full max-w-2xl max-h-[80vh] flex flex-col bg-white dark:bg-zinc-900 rounded-lg shadow-2xl text-sm" data-inbox-summary>
        <div class="flex items-center justify-between px-5 py-3 border-b border-gray-200 dark:border-zinc-800">
          <h2 class="font-semibold text-gray-800 dark:text-zinc-100">
            ✨ Résumé des fils non lus
            <span v-if="threads.length" class="font-normal text-gray-500">({{ threads.length }}{{ truncated ? ' premiers' : '' }})</span>
          </h2>
          <button type="button" class="text-gray-400 hover:text-gray-700" title="Fermer (Échap)" @click="emit('close')">✕</button>
        </div>

        <div class="overflow-y-auto px-5 py-4 space-y-5">
          <p v-if="!threads.length" class="text-gray-500">Aucun fil non lu dans cette liste.</p>
          <p v-else-if="loading" class="text-gray-500">Lecture et résumé de {{ threads.length }} fil{{ threads.length > 1 ? 's' : '' }}…</p>
          <p v-else-if="error" class="text-red-600">{{ error }}</p>

          <section v-for="group in groups" :key="group.priority">
            <h3 class="text-xs font-semibold uppercase tracking-wider mb-2" :class="group.color">{{ group.label }}</h3>
            <ul class="space-y-1">
              <li v-for="item in group.items" :key="item.id">
                <button type="button"
                  class="w-full text-left px-3 py-2 rounded-md hover:bg-gray-100 dark:hover:bg-zinc-800"
                  @click="emit('open', item.id)">
                  <div class="font-medium text-gray-800 dark:text-zinc-100 truncate">{{ subjectOf(item.id) }}</div>
                  <div class="text-gray-600 dark:text-zinc-400">{{ item.summary }}</div>
                </button>
              </li>
            </ul>
          </section>

          <p v-if="missing.length" class="text-xs text-gray-500">
            Non résumés : {{ missing.map(subjectOf).join(' · ') }}
          </p>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { Message } from '../types'

const MAX_THREADS = 30

const props = defineProps<{ messages: Message[] }>()
const emit = defineEmits<{ (e: 'close'): void; (e: 'open', threadId: string): void }>()

interface ThreadSummary { id: string; summary: string; priority: 'high' | 'normal' | 'low' }

const root = ref<HTMLElement | null>(null)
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

onMounted(async () => {
  root.value?.focus()
  if (!threads.value.length) return
  loading.value = true
  try {
    summaries.value = await invoke<ThreadSummary[]>('summarize_threads', {
      threadIds: threads.value.map(m => m.id),
      today: today(),
    })
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
})
</script>
