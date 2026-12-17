<template>
  <section class="border-t border-gray-200 dark:border-zinc-800 mt-2 pt-2 text-sm" data-mailing-lists>
    <div class="flex items-center gap-1 px-3 py-1">
      <button type="button" class="flex-1 flex items-center gap-1 text-left font-semibold text-gray-700 dark:text-zinc-200"
        :aria-expanded="expanded" @click="toggle">
        <span class="w-3 text-gray-500 dark:text-zinc-400">{{ expanded ? '▾' : '▸' }}</span>
        Listes
        <span v-if="totalUnread" class="ml-1 text-xs font-normal text-gray-500 dark:text-zinc-400">{{ formatCount(totalUnread) }} non lus</span>
      </button>
      <button v-if="expanded" type="button" class="p-1 text-gray-500 hover:text-gray-700 dark:hover:text-zinc-200 dark:text-zinc-400"
        title="Rafraîchir les compteurs" :disabled="loading" @click="load">
        <span :class="{ 'inline-block animate-spin': loading }">↻</span>
      </button>
    </div>

    <div v-if="expanded" class="px-2 pb-2">
      <input v-model="filter" type="search" placeholder="Filtrer les listes…"
        class="w-full mb-1 px-2 py-1 text-xs rounded border border-gray-200 dark:border-zinc-700 bg-white dark:bg-zinc-900" />
      <label class="flex items-center gap-1 px-1 mb-1 text-xs text-gray-500 dark:text-zinc-400">
        <input v-model="unreadOnly" type="checkbox" /> Seulement les listes non lues
      </label>

      <p v-if="error" class="px-1 text-xs text-red-600 dark:text-red-400">{{ error }}</p>
      <p v-else-if="!loading && !filtered.length" class="px-1 text-xs text-gray-500 dark:text-zinc-400">Aucune liste.</p>

      <ul>
        <li v-for="(list, i) in shown" :key="list.tag" class="group"
          :class="{ 'mt-1 pt-1 border-t border-gray-200 dark:border-zinc-700': i > 0 && i === pinned.length }"
          :data-favorite="isFavorite(list.tag) || undefined">
          <div class="flex items-center gap-1 rounded px-1"
            :class="list.tag === selectedTag ? 'bg-blue-50 dark:bg-blue-900/30' : 'hover:bg-gray-100 dark:hover:bg-zinc-800'">
            <button type="button" class="flex-1 min-w-0 flex items-center gap-2 py-1 text-left" :title="list.name"
              @click="emit('select', list.tag)">
              <span class="truncate" :class="list.unread ? 'font-medium text-gray-800 dark:text-zinc-100' : 'text-gray-500 dark:text-zinc-400'">{{ list.name }}</span>
              <span v-if="list.unread" class="ml-auto shrink-0 text-xs text-blue-600 dark:text-blue-400">{{ formatCount(list.unread) }}</span>
            </button>
            <button type="button" data-favorite-toggle class="shrink-0 px-0.5 focus:opacity-100"
              :class="isFavorite(list.tag) ? 'text-amber-500 hover:text-amber-600' : 'text-gray-500 hover:text-amber-500 opacity-0 group-hover:opacity-100 dark:text-zinc-400'"
              :title="isFavorite(list.tag) ? 'Retirer des favorites' : 'Épingler en haut (favorite)'"
              :aria-pressed="isFavorite(list.tag)" :aria-label="`Favorite : ${list.name}`"
              @click="toggleFavorite(list.tag)">{{ isFavorite(list.tag) ? '★' : '☆' }}</button>
            <button type="button" class="shrink-0 px-1 text-gray-500 hover:text-gray-700 opacity-0 group-hover:opacity-100 focus:opacity-100 dark:text-zinc-400"
              :class="{ 'opacity-100': active?.tag === list.tag }"
              title="Actions sur la liste" :aria-label="`Actions sur ${list.name}`" @click="openActions(list)">⋯</button>
          </div>

          <!-- Actions, toujours confirmées -->
          <div v-if="active?.tag === list.tag" class="mx-1 mb-1 p-2 rounded border border-gray-200 dark:border-zinc-700 bg-gray-50 dark:bg-zinc-900 text-xs space-y-2" data-list-actions>
            <template v-if="active.step === 'menu'">
              <button type="button" class="block w-full text-left hover:underline disabled:opacity-50 disabled:no-underline"
                :disabled="!list.unread" @click="active.step = 'confirm-read'">
                Tout marquer lu ({{ formatCount(list.unread) }})
              </button>
              <button type="button" class="block w-full text-left hover:underline" @click="loadUnsubscribe(list)">Se désabonner…</button>
              <button type="button" class="block text-gray-500 hover:underline dark:text-zinc-400" @click="active = null">Fermer</button>
            </template>

            <template v-else-if="active.step === 'confirm-read'">
              <p>Marquer {{ formatCount(list.unread) }} message{{ list.unread > 1 ? 's' : '' }} de <b>{{ list.name }}</b> comme lu{{ list.unread > 1 ? 's' : '' }} ?</p>
              <div class="flex gap-2">
                <button type="button" class="px-2 py-1 rounded bg-blue-600 text-white disabled:opacity-60" :disabled="busy" @click="markRead(list)">
                  {{ busy ? 'En cours…' : 'Confirmer' }}
                </button>
                <button type="button" class="px-2 py-1 rounded border border-gray-300 dark:border-zinc-700" :disabled="busy" @click="active = null">Annuler</button>
              </div>
            </template>

            <template v-else-if="active.step === 'unsubscribe'">
              <p v-if="busy && !active.info">Lecture de l'en-tête de désinscription…</p>
              <template v-else-if="active.info">
                <p>Se désabonner de <b>{{ list.name }}</b> :</p>
                <button v-if="active.info.oneClick" type="button" class="block w-full text-left px-2 py-1 rounded bg-red-600 text-white disabled:opacity-60"
                  :disabled="busy" title="Demande RFC 8058 envoyée au serveur de la liste" @click="unsubscribeOneClick(list)">
                  {{ busy ? 'Envoi…' : 'Se désabonner en un clic' }}
                </button>
                <button v-if="active.info.mailto" type="button" class="block w-full text-left px-2 py-1 rounded border border-gray-300 hover:bg-white dark:hover:bg-zinc-800 dark:border-zinc-700"
                  :title="`Ouvre un message pré-rempli pour ${active.info.mailto.to}, à vérifier et envoyer`"
                  @click="emit('compose', active.info.mailto); active = null">
                  Écrire à l'adresse de désinscription…
                </button>
                <button v-if="active.info.web" type="button" class="block w-full text-left px-2 py-1 rounded border border-gray-300 hover:bg-white dark:hover:bg-zinc-800 dark:border-zinc-700"
                  @click="openPage(list)">
                  Ouvrir la page de désinscription
                </button>
                <p v-if="!active.info.oneClick && !active.info.mailto && !active.info.web" class="text-gray-500 dark:text-zinc-400">
                  Cette liste n'indique aucun moyen de se désabonner (pas d'en-tête List-Unsubscribe).
                </p>
              </template>
              <button type="button" class="block text-gray-500 hover:underline dark:text-zinc-400" :disabled="busy" @click="active = null">{{ active.message ? 'Fermer' : 'Annuler' }}</button>
            </template>

            <p v-if="active.message" class="text-green-700 dark:text-green-400">{{ active.message }}</p>
            <p v-if="active.error" class="text-red-600 dark:text-red-400">{{ active.error }}</p>
          </div>
        </li>
      </ul>

      <button v-if="others.length > shownOthers.length" type="button" class="px-1 text-xs text-blue-600 hover:underline dark:text-blue-400" @click="showAll = true">
        Afficher toutes ({{ others.length }})
      </button>
      <button v-else-if="showAll && others.length > PAGE" type="button" class="px-1 text-xs text-blue-600 hover:underline dark:text-blue-400" @click="showAll = false">
        Réduire
      </button>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { MailingList, UnsubscribeInfo, Mailto } from '../types'

const PAGE = 12
const EXPANDED_KEY = 'notmuchtauri.mailingLists.expanded'

const props = defineProps<{
  selectedTag: string | null
  /** `lists/…` tags pinned at the top (config `favorite_lists`). */
  favorites: string[]
  /** Bumped by the parent after a sync: counts are reloaded. */
  refreshKey: number
}>()
const emit = defineEmits<{
  (e: 'select', tag: string): void
  (e: 'compose', mailto: Mailto): void
  /** Messages of the list changed (marked read). */
  (e: 'changed', tag: string): void
  /** The favorites saved in the config. */
  (e: 'favorites-changed', favorites: string[]): void
}>()

interface ActiveAction {
  tag: string
  step: 'menu' | 'confirm-read' | 'unsubscribe'
  info?: UnsubscribeInfo
  message?: string
  error?: string
}

const lists = ref<MailingList[]>([])
const loading = ref(false)
const error = ref('')
const expanded = ref(localStorage.getItem(EXPANDED_KEY) !== 'false')
const filter = ref('')
const unreadOnly = ref(true)
const showAll = ref(false)
const active = ref<ActiveAction | null>(null)
const busy = ref(false)

const numberFormat = new Intl.NumberFormat('fr-FR')
const formatCount = (n: number) => numberFormat.format(n)

const totalUnread = computed(() => lists.value.reduce((sum, l) => sum + l.unread, 0))
const fold = (s: string) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase()
const favoriteSet = computed(() => new Set(props.favorites))
const isFavorite = (tag: string) => favoriteSet.value.has(tag)
// Favorites are always listed (even read), unless the text filter excludes them.
const filtered = computed(() => {
  const needle = fold(filter.value.trim())
  return lists.value.filter(l =>
    (needle ? fold(l.name).includes(needle) : !unreadOnly.value || l.unread > 0 || isFavorite(l.tag)) || l.tag === props.selectedTag)
})
const pinned = computed(() => filtered.value.filter(l => isFavorite(l.tag)))
const others = computed(() => filtered.value.filter(l => !isFavorite(l.tag)))
const shownOthers = computed(() => (showAll.value ? others.value : others.value.slice(0, PAGE)))
const shown = computed(() => [...pinned.value, ...shownOthers.value])

async function toggleFavorite(tag: string) {
  error.value = ''
  try {
    const favorites = await invoke<string[]>('set_list_favorite', { tag, favorite: !isFavorite(tag) })
    emit('favorites-changed', favorites)
  } catch (e) {
    error.value = `Favorite non enregistrée : ${e}`
  }
}

watch(filter, () => { showAll.value = false })

async function load() {
  loading.value = true
  error.value = ''
  try {
    lists.value = await invoke<MailingList[]>('mailing_lists')
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}

function toggle() {
  expanded.value = !expanded.value
  localStorage.setItem(EXPANDED_KEY, String(expanded.value))
  if (expanded.value) load()
}

function openActions(list: MailingList) {
  active.value = active.value?.tag === list.tag ? null : { tag: list.tag, step: 'menu' }
}

async function markRead(list: MailingList) {
  busy.value = true
  try {
    const count = await invoke<number>('mark_list_read', { tag: list.tag })
    active.value = { tag: list.tag, step: 'menu', message: `${formatCount(count)} message${count > 1 ? 's' : ''} marqué${count > 1 ? 's' : ''} lu${count > 1 ? 's' : ''}.` }
    emit('changed', list.tag)
    await load()
  } catch (e) {
    if (active.value) active.value.error = String(e)
  } finally {
    busy.value = false
  }
}

async function loadUnsubscribe(list: MailingList) {
  active.value = { tag: list.tag, step: 'unsubscribe' }
  busy.value = true
  try {
    const info = await invoke<UnsubscribeInfo>('list_unsubscribe_info', { tag: list.tag })
    if (active.value?.tag === list.tag) active.value.info = info
  } catch (e) {
    if (active.value?.tag === list.tag) active.value.error = String(e)
  } finally {
    busy.value = false
  }
}

async function unsubscribeOneClick(list: MailingList) {
  busy.value = true
  try {
    await invoke('unsubscribe_one_click', { tag: list.tag })
    if (active.value) {
      active.value.message = 'Demande de désabonnement acceptée par le serveur de la liste.'
      active.value.info = undefined
    }
  } catch (e) {
    if (active.value) active.value.error = String(e)
  } finally {
    busy.value = false
  }
}

async function openPage(list: MailingList) {
  try {
    await invoke('open_unsubscribe_page', { tag: list.tag })
  } catch (e) {
    if (active.value) active.value.error = String(e)
  }
}

watch(() => props.refreshKey, () => { if (expanded.value) load() })
onMounted(() => { if (expanded.value) load() })
</script>
