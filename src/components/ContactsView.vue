<template>
  <div class="h-full flex bg-white dark:bg-zinc-950 text-sm" data-contacts>
    <!-- Liste -->
    <div class="w-80 shrink-0 border-r border-gray-200 dark:border-zinc-800 flex flex-col">
      <div class="p-3 space-y-2 border-b border-gray-200 dark:border-zinc-800">
        <div class="flex items-center justify-between">
          <h2 class="text-base font-semibold text-gray-800 dark:text-zinc-100">
            👥 Contacts <span class="font-normal text-gray-500 dark:text-zinc-400">({{ contacts.length }})</span>
          </h2>
          <button type="button" data-contact-new
            class="px-2 py-1 text-xs rounded-md bg-blue-600 text-white hover:bg-blue-700" @click="startNew">+ Nouveau</button>
        </div>
        <input v-model="filter" type="search" placeholder="Filtrer (nom, adresse, organisation)…" data-contact-filter
          class="w-full px-2 py-1.5 rounded-md border border-gray-300 bg-white dark:bg-zinc-900 dark:border-zinc-700 dark:text-zinc-100" />
        <div class="flex items-center gap-2 text-xs">
          <button type="button" data-contact-import :disabled="busy"
            class="px-2 py-1 rounded border border-gray-300 hover:bg-gray-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800 dark:text-zinc-200"
            @click="importFiles">Importer .vcf…</button>
          <button type="button" data-contact-export :disabled="busy || !contacts.length"
            class="px-2 py-1 rounded border border-gray-300 hover:bg-gray-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800 dark:text-zinc-200"
            @click="exportFile">{{ selected.size ? `Exporter la sélection (${selected.size})…` : 'Tout exporter…' }}</button>
        </div>
        <div v-if="sync?.configured" class="flex items-center gap-2 text-xs text-gray-600 dark:text-zinc-400" data-carddav-bar>
          <button type="button" data-carddav-sync :disabled="syncing || sync.running"
            class="px-2 py-1 rounded border border-gray-300 hover:bg-gray-100 disabled:opacity-50 dark:border-zinc-700 dark:hover:bg-zinc-800 dark:text-zinc-200"
            @click="syncNow">{{ syncing || sync.running ? 'Synchronisation…' : '🔄 Synchroniser' }}</button>
          <span class="truncate" :title="syncSummary" data-carddav-summary>{{ syncSummary }}</span>
        </div>
        <p v-if="sync?.configured && sync.error" class="text-xs text-red-600 dark:text-red-400" data-carddav-error>{{ sync.error }}</p>
        <p v-if="sync?.report?.conflicts" class="text-xs text-amber-700 dark:text-amber-400" data-carddav-conflicts>
          {{ sync.report.conflicts }} fiche{{ sync.report.conflicts > 1 ? 's' : '' }} modifiée{{ sync.report.conflicts > 1 ? 's' : '' }} des deux côtés :
          version du serveur gardée, la vôtre copiée dans {{ dir }}/conflicts.
        </p>
      </div>
      <p v-if="error" class="px-3 py-2 text-xs text-red-600 dark:text-red-400" data-contact-error>{{ error }}</p>
      <p v-if="notice" class="px-3 py-2 text-xs text-green-700 dark:text-green-400" data-contact-notice>{{ notice }}</p>
      <ul class="flex-1 overflow-y-auto">
        <li v-for="c in filtered" :key="c.id" data-contact-row
          class="flex items-center gap-2 px-3 py-2 cursor-pointer border-b border-gray-100 dark:border-zinc-900"
          :class="editing?.id === c.id ? 'bg-blue-50 dark:bg-zinc-800' : 'hover:bg-gray-50 dark:hover:bg-zinc-900'"
          @click="edit(c)">
          <input type="checkbox" :checked="selected.has(c.id)" :aria-label="`Sélectionner ${label(c)}`"
            @click.stop="toggle(c.id)" />
          <div class="min-w-0">
            <div class="font-medium text-gray-800 dark:text-zinc-100 truncate">{{ label(c) }}</div>
            <div class="text-xs text-gray-500 dark:text-zinc-400 truncate">{{ [c.emails[0], c.org].filter(Boolean).join(' · ') }}</div>
          </div>
        </li>
        <li v-if="!filtered.length" class="px-3 py-4 text-gray-500 dark:text-zinc-400">
          {{ contacts.length ? 'Aucun contact ne correspond.' : 'Aucun contact. Crée-en un ou importe un fichier .vcf.' }}
        </li>
        <template v-if="directory.state !== 'off'">
          <li class="px-3 pt-3 pb-1 text-xs font-semibold uppercase tracking-wide text-gray-500 dark:text-zinc-400" data-directory>
            Annuaire
            <span v-if="directory.state === 'loading'" class="font-normal normal-case">· recherche…</span>
          </li>
          <li v-if="directory.error" class="px-3 py-1 text-xs text-red-600 dark:text-red-400" data-directory-error>{{ directory.error }}</li>
          <li v-else-if="directory.state === 'done' && !directoryHits.length" class="px-3 py-1 text-xs text-gray-500 dark:text-zinc-400">
            Personne d'autre dans l'annuaire.
          </li>
          <li v-for="p in directoryHits" :key="p.dn" data-directory-row
            class="px-3 py-2 border-b border-gray-100 dark:border-zinc-900">
            <div class="font-medium text-gray-800 dark:text-zinc-100 truncate">{{ p.name || p.emails[0] }}</div>
            <div class="text-xs text-gray-500 dark:text-zinc-400 truncate">{{ [p.emails[0], p.org].filter(Boolean).join(' · ') }}</div>
            <div class="mt-1 flex gap-2 text-xs">
              <button type="button" class="text-blue-600 dark:text-blue-400" data-directory-add @click="addFromDirectory(p)">👤+ Ajouter aux contacts</button>
              <button type="button" class="text-blue-600 dark:text-blue-400" @click="emit('compose', { to: recipientOf(p.name, p.emails[0]), subject: '', body: '' })">✉️ Écrire</button>
            </div>
          </li>
        </template>
      </ul>
      <p class="p-3 text-[11px] text-gray-400 dark:text-zinc-500 break-all" :title="dir">
        Dossier : {{ dir }}
      </p>
    </div>

    <!-- Fiche -->
    <div class="flex-1 overflow-y-auto">
      <form v-if="editing" class="max-w-xl mx-auto px-6 py-5 space-y-3" data-contact-form @submit.prevent="saveContact">
        <h3 class="text-lg font-semibold text-gray-800 dark:text-zinc-100">{{ editing.id ? label(editing) : 'Nouveau contact' }}</h3>
        <label class="block">
          <span class="text-xs text-gray-600 dark:text-zinc-400">Nom complet</span>
          <input v-model="editing.fullName" data-field="fullName" :class="inputClass" />
        </label>
        <fieldset>
          <legend class="text-xs text-gray-600 dark:text-zinc-400">Adresses e-mail</legend>
          <div v-for="(_, i) in editing.emails" :key="'e' + i" class="flex gap-2 mt-1">
            <input v-model="editing.emails[i]" type="email" data-field="email" :class="inputClass" />
            <button type="button" class="px-2 text-gray-500 hover:text-red-600" :aria-label="`Retirer l'adresse ${i + 1}`"
              @click="editing.emails.splice(i, 1)">×</button>
          </div>
          <button type="button" class="mt-1 text-xs text-blue-600 dark:text-blue-400" data-add-email
            @click="editing.emails.push('')">+ Ajouter une adresse</button>
        </fieldset>
        <fieldset>
          <legend class="text-xs text-gray-600 dark:text-zinc-400">Téléphones</legend>
          <div v-for="(_, i) in editing.phones" :key="'t' + i" class="flex gap-2 mt-1">
            <input v-model="editing.phones[i]" type="tel" data-field="phone" :class="inputClass" />
            <button type="button" class="px-2 text-gray-500 hover:text-red-600" :aria-label="`Retirer le téléphone ${i + 1}`"
              @click="editing.phones.splice(i, 1)">×</button>
          </div>
          <button type="button" class="mt-1 text-xs text-blue-600 dark:text-blue-400"
            @click="editing.phones.push('')">+ Ajouter un téléphone</button>
        </fieldset>
        <div class="grid grid-cols-2 gap-3">
          <label class="block">
            <span class="text-xs text-gray-600 dark:text-zinc-400">Organisation</span>
            <input v-model="editing.org" data-field="org" :class="inputClass" />
          </label>
          <label class="block">
            <span class="text-xs text-gray-600 dark:text-zinc-400">Fonction</span>
            <input v-model="editing.title" data-field="title" :class="inputClass" />
          </label>
        </div>
        <label class="block">
          <span class="text-xs text-gray-600 dark:text-zinc-400">Note</span>
          <textarea v-model="editing.note" rows="3" data-field="note" :class="inputClass" />
        </label>
        <div class="flex items-center gap-2 pt-2">
          <button type="submit" data-contact-save :disabled="busy"
            class="px-3 py-1.5 rounded-md bg-blue-600 text-white hover:bg-blue-700 disabled:opacity-50">Enregistrer</button>
          <button type="button" class="px-3 py-1.5 rounded-md border border-gray-300 dark:border-zinc-700 dark:text-zinc-200"
            @click="editing = null">Fermer</button>
          <button v-if="editing.id && editing.emails.some(e => e.trim())" type="button" data-contact-write
            class="px-3 py-1.5 rounded-md border border-gray-300 dark:border-zinc-700 dark:text-zinc-200"
            @click="write(editing)">✉️ Écrire</button>
          <span class="flex-1" />
          <template v-if="editing.id">
            <template v-if="confirmDelete">
              <span class="text-xs text-red-700 dark:text-red-300">Supprimer ce contact ?</span>
              <button type="button" data-contact-delete-confirm class="px-2 py-1 text-xs rounded bg-red-600 text-white" @click="remove">Supprimer</button>
              <button type="button" class="px-2 py-1 text-xs rounded border border-gray-300 dark:border-zinc-700 dark:text-zinc-200" @click="confirmDelete = false">Non</button>
            </template>
            <button v-else type="button" data-contact-delete class="text-xs text-gray-500 hover:text-red-600 dark:text-zinc-400"
              @click="confirmDelete = true">Supprimer…</button>
          </template>
        </div>
      </form>
      <p v-else class="p-6 text-gray-500 dark:text-zinc-400">Choisis un contact, ou crée-en un.</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import { open, save } from '@tauri-apps/plugin-dialog'
import type { CardDavStatus, Contact, ContactImportReport, DirectoryEntry, Mailto } from '../types'
import { contactsVersion, emptyContact, recipientOf } from '../utils/contacts'
import { defaultDialogDir, defaultSavePath } from '../utils/dialogDir'

const emit = defineEmits<{ (e: 'compose', mailto: Mailto): void }>()

const inputClass = 'mt-0.5 w-full px-2 py-1.5 rounded-md border border-gray-300 bg-white dark:bg-zinc-900 dark:border-zinc-700 dark:text-zinc-100'

const contacts = ref<Contact[]>([])
const filter = ref('')
const editing = ref<Contact | null>(null)
const selected = ref(new Set<string>())
const confirmDelete = ref(false)
const busy = ref(false)
const error = ref('')
const notice = ref('')
const dir = ref('')

/** Sans accents ni casse, pour que « helene » trouve « Hélène ». */
const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()

const filtered = computed(() => {
  const q = fold(filter.value.trim())
  if (!q) return contacts.value
  return contacts.value.filter(c => fold([c.fullName, ...c.emails, c.org, c.title, ...c.phones].join(' ')).includes(q))
})

function label(c: Contact): string {
  return c.fullName.trim() || c.emails[0] || '(sans nom)'
}

async function load() {
  try {
    contacts.value = await invoke<Contact[]>('contacts_list')
    const ids = new Set(contacts.value.map(c => c.id))
    selected.value = new Set([...selected.value].filter(id => ids.has(id)))
  } catch (e) {
    error.value = String(e)
  }
}

function changed() {
  contactsVersion.value++
}

function clearMessages() {
  error.value = ''
  notice.value = ''
}

function startNew() {
  clearMessages()
  confirmDelete.value = false
  editing.value = { ...emptyContact(), emails: [''] }
}

function edit(c: Contact) {
  clearMessages()
  confirmDelete.value = false
  editing.value = { ...c, emails: [...c.emails], phones: [...c.phones] }
}

function toggle(id: string) {
  const next = new Set(selected.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  selected.value = next
}

async function saveContact() {
  if (!editing.value) return
  clearMessages()
  busy.value = true
  try {
    const payload = {
      ...editing.value,
      emails: editing.value.emails.map(e => e.trim()).filter(Boolean),
      phones: editing.value.phones.map(p => p.trim()).filter(Boolean),
    }
    const saved = await invoke<Contact>('contact_save', { contact: payload })
    editing.value = { ...saved, emails: [...saved.emails], phones: [...saved.phones] }
    notice.value = 'Contact enregistré.'
    await load()
    changed()
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}

async function remove() {
  if (!editing.value?.id) return
  clearMessages()
  try {
    await invoke('contact_delete', { id: editing.value.id })
    editing.value = null
    confirmDelete.value = false
    notice.value = 'Contact supprimé.'
    await load()
    changed()
  } catch (e) {
    error.value = String(e)
  }
}

function write(c: Contact) {
  const email = c.emails.find(e => e.trim())
  if (email) emit('compose', { to: recipientOf(c.fullName, email.trim()), subject: '', body: '' })
}

async function importFiles() {
  clearMessages()
  const picked = await open({
    multiple: true,
    directory: false,
    defaultPath: (await defaultDialogDir()) ?? undefined,
    filters: [{ name: 'vCard', extensions: ['vcf', 'vcard'] }],
  })
  const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked]
  if (!paths.length) return
  busy.value = true
  const total: ContactImportReport = { added: 0, updated: 0, skipped: 0 }
  const failures: string[] = []
  for (const path of paths) {
    try {
      const r = await invoke<ContactImportReport>('contacts_import', { path })
      total.added += r.added
      total.updated += r.updated
      total.skipped += r.skipped
    } catch (e) {
      failures.push(`${path.split(/[\\/]/).pop()} : ${e}`)
    }
  }
  busy.value = false
  notice.value = `${total.added} ajouté${total.added > 1 ? 's' : ''}, ${total.updated} mis à jour, ${total.skipped} déjà à jour ou ignoré${total.skipped > 1 ? 's' : ''}.`
  if (failures.length) error.value = failures.join(' — ')
  await load()
  changed()
}

async function exportFile() {
  clearMessages()
  const ids = [...selected.value]
  const path = await save({
    defaultPath: await defaultSavePath(ids.length ? 'contacts-selection.vcf' : 'contacts.vcf'),
    filters: [{ name: 'vCard', extensions: ['vcf'] }],
  })
  if (!path) return
  busy.value = true
  try {
    const n = await invoke<number>('contacts_export', { path, ids })
    notice.value = `${n} contact${n > 1 ? 's' : ''} exporté${n > 1 ? 's' : ''}.`
  } catch (e) {
    error.value = String(e)
  } finally {
    busy.value = false
  }
}

onMounted(async () => {
  dir.value = await invoke<string>('contacts_dir').catch(() => '')
  await load()
})

// --- Annuaire LDAP : cherché à partir de 3 caractères du filtre ---
const directory = ref<{ state: 'off' | 'loading' | 'done'; hits: DirectoryEntry[]; error: string }>({ state: 'off', hits: [], error: '' })
/** Résultats de l'annuaire qui ne sont pas déjà des contacts. */
const directoryHits = computed(() => {
  const known = new Set(contacts.value.flatMap(c => c.emails.map(e => e.toLowerCase())))
  return directory.value.hits.filter(p => !p.emails.some(e => known.has(e.toLowerCase())))
})
let directoryTimer: ReturnType<typeof setTimeout> | undefined
let directorySeq = 0
watch(filter, q => {
  clearTimeout(directoryTimer)
  const seq = ++directorySeq
  if (q.trim().length < 3) { directory.value = { state: 'off', hits: [], error: '' }; return }
  directoryTimer = setTimeout(async () => {
    directory.value = { ...directory.value, state: 'loading', error: '' }
    try {
      const hits = await invoke<DirectoryEntry[]>('ldap_search', { query: q.trim() })
      if (seq === directorySeq) directory.value = { state: 'done', hits, error: '' }
    } catch (e) {
      if (seq !== directorySeq) return
      // Pas d'annuaire configuré : la section reste cachée.
      directory.value = String(e).includes('Aucun annuaire') ? { state: 'off', hits: [], error: '' } : { state: 'done', hits: [], error: String(e) }
    }
  }, 400)
})

async function addFromDirectory(p: DirectoryEntry) {
  clearMessages()
  try {
    const saved = await invoke<Contact>('contact_save', {
      contact: { ...emptyContact(), fullName: p.name, emails: [...p.emails], phones: [...p.phones], org: p.org, title: p.title },
    })
    notice.value = `${saved.fullName || saved.emails[0]} ajouté aux contacts.`
    await load()
    changed()
    edit(saved)
  } catch (e) {
    error.value = String(e)
  }
}

// Ajout depuis un message (« Ajouter aux contacts ») : la liste se recharge.
watch(contactsVersion, load)

// --- Synchronisation CardDAV ---
const sync = ref<CardDavStatus | null>(null)
const syncing = ref(false)
let unlistenSync: UnlistenFn | undefined

const syncSummary = computed(() => {
  const s = sync.value
  if (!s?.lastSync) return 'Jamais synchronisé'
  const when = new Date(s.lastSync * 1000).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })
  if (s.error) return `Échec à ${when}`
  const r = s.report
  if (!r) return `Synchronisé à ${when}`
  const parts = [
    r.received && `${r.received} reçu${r.received > 1 ? 's' : ''}`,
    r.sent && `${r.sent} envoyé${r.sent > 1 ? 's' : ''}`,
    (r.deletedLocal + r.deletedRemote) && `${r.deletedLocal + r.deletedRemote} supprimé${r.deletedLocal + r.deletedRemote > 1 ? 's' : ''}`,
    r.errors.length && `${r.errors.length} erreur${r.errors.length > 1 ? 's' : ''}`,
  ].filter(Boolean)
  return `Synchronisé à ${when}${parts.length ? ' : ' + parts.join(', ') : ', rien de nouveau'}`
})

async function refreshSync() {
  sync.value = await invoke<CardDavStatus>('carddav_status').catch(() => null)
}

async function syncNow() {
  clearMessages()
  syncing.value = true
  try {
    await invoke('carddav_sync')
  } catch {
    // L'erreur est dans l'état de synchronisation.
  } finally {
    syncing.value = false
    await refreshSync()
    await load()
    changed()
  }
}

onMounted(async () => {
  await refreshSync()
  // Synchronisation automatique (toutes les 15 min) ou lancée ailleurs.
  unlistenSync = await listen('contacts-synced', async () => {
    await refreshSync()
    await load()
    changed()
  })
})
onUnmounted(() => unlistenSync?.())
</script>
