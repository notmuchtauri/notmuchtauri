<template>
  <div ref="threadRoot" class="max-w-8xl mx-auto p-2 space-y-8">
    <div v-for="(thread, threadIndex) in threads" :key="threadIndex" class="space-y-4">
      <div class="flex items-start gap-2 border-b pb-2 mb-4">
        <h2 class="flex-1 text-xl font-bold text-gray-800 dark:text-zinc-100">
          Sujet : {{ thread.roots[0]?.subject || 'Sans objet' }}
        </h2>
        <div v-if="threadIndex === 0" class="shrink-0 flex items-center rounded-md border border-gray-200 dark:border-zinc-700 text-xs" role="group" aria-label="Taille du texte" data-text-size>
          <button type="button" class="px-2 py-1 rounded-l-md text-gray-700 dark:text-zinc-300 hover:bg-gray-100 dark:hover:bg-zinc-800 disabled:opacity-40"
            title="Réduire le texte (Ctrl+−)" aria-label="Réduire le texte" :disabled="mailZoom <= MAIL_ZOOM_STEPS[0]" @click="stepMailZoom(-1)">A−</button>
          <button type="button" class="px-1.5 py-1 tabular-nums text-gray-600 dark:text-zinc-400 hover:bg-gray-100 dark:hover:bg-zinc-800"
            title="Taille normale (Ctrl+0)" aria-label="Taille de texte normale" @click="resetMailZoom">{{ Math.round(mailZoom * 100) }} %</button>
          <button type="button" class="px-2 py-1 rounded-r-md text-gray-700 dark:text-zinc-300 hover:bg-gray-100 dark:hover:bg-zinc-800 disabled:opacity-40"
            title="Agrandir le texte (Ctrl++)" aria-label="Agrandir le texte" :disabled="mailZoom >= MAIL_ZOOM_STEPS[MAIL_ZOOM_STEPS.length - 1]" @click="stepMailZoom(1)">A+</button>
        </div>
        <button v-if="threadIndex === 0 && threadId" type="button" data-mute-toggle
          class="shrink-0 px-2 py-1 text-xs rounded-md border transition-colors disabled:opacity-60"
          :class="isMuted ? 'border-amber-300 bg-amber-50 text-amber-800 hover:bg-amber-100 dark:border-amber-800 dark:bg-amber-900/30 dark:text-amber-300 dark:hover:bg-amber-900/50' : 'border-gray-200 text-gray-600 hover:bg-gray-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800'"
          :title="isMuted ? 'Les nouvelles réponses reviendront dans la boîte de réception' : 'Retire le fil de la boîte de réception, ainsi que ses prochaines réponses'"
          :disabled="muteBusy" @click="toggleMute">
          {{ isMuted ? '🔔 Réactiver' : '🔕 Mettre en sourdine' }}
        </button>
      </div>
      <p v-if="threadIndex === 0 && muteError" class="text-xs text-red-600 dark:text-red-400">{{ muteError }}</p>
                          <!-- INSÉRER ICI VOTRE COMPOSANT AI Copilot -->
        <AiCopilot v-if="config()?.llm && config().llm?.api_key && 
        config().llm?.api_url && config().llm?.model"  
        layout="horizontal"
        message="Comment puis-je vous aider à comprendre ce thread ?"
        :email-context="formatThreadsForLlm(props.threads)"
        :selection="threadSelection" />

        <ThreadSuggestions v-if="threadIndex === 0 && hasLlm && threadId"
          :context="formatThreadsForLlm(props.threads)"
          :current-tags="threadTags"
          :can-task="!!config()?.rmtmmail"
          :apply-tag-fn="applyThreadTag"
          @task="openTask" @event="openEvent" />

      
      <!-- Affichage de la racine du thread -->
      <MessageNode 
        v-for="rootMsg in thread.roots" 
        :key="rootMsg.id" 
        :message="rootMsg"
        :depth="0"
      />
    </div>


    <RtmTaskModal :is-open="taskPrefill !== null" :message="latestMessage" :prefill="taskPrefill"
      @close="taskPrefill = null" @task-created="taskPrefill = null" />
    <IcsEventModal :is-open="eventPrefill !== null" :message="latestMessage" :prefill="eventPrefill"
      @close="eventPrefill = null" @event-created="eventPrefill = null" />
  </div>
</template>

<script setup lang="ts">
import { computed, inject, nextTick, onMounted, onUnmounted, PropType, provide, ref } from 'vue'
import MessageNode from './MessageNode.vue'
// Assurez-vous d'importer vos interfaces ici
import type { AppConfig, CopilotSelection, MessageDto, ThreadDto } from '../types' 
import AiCopilot from './AiCopilot.vue'
import ThreadSuggestions from './ThreadSuggestions.vue'
import RtmTaskModal from './RtmTaskModal.vue'
import IcsEventModal from './IcsEventModal.vue'
import { invoke } from '@tauri-apps/api/core'
import { MAIL_ZOOM_STEPS, mailZoom, resetMailZoom, stepMailZoom } from '../composables/useUiPrefs'

const props  =defineProps({
  threads: {
    type: Array as PropType<ThreadDto[]>,
    required: true
  },
  /** Identifiant notmuch du fil (pour l'étiqueter en entier). */
  threadId: {
    type: String,
    default: ''
  }
})
const config:  ()=>AppConfig = inject(/* key */ 'appConfig')!

// --- Message le plus récent du fil : déplié par défaut (avec les non lus) et amené à l'écran ---
const latestMessageId = computed(() => {
  let latest: MessageDto | undefined
  const walk = (m: MessageDto) => {
    if (!latest || m.timestamp > latest.timestamp) latest = m
    m.replies.forEach(walk)
  }
  props.threads.forEach(t => t.roots.forEach(walk))
  return latest?.id ?? null
})
provide('latestMessageId', latestMessageId)

// --- Suggestions de l'IA : tags, tâche RTM, événement ---
const hasLlm = computed(() => !!config()?.llm?.api_url && !!config()?.llm?.model)

const allMessages = computed(() => {
  const out: MessageDto[] = []
  const walk = (m: MessageDto) => { out.push(m); m.replies.forEach(walk) }
  props.threads.forEach(t => t.roots.forEach(walk))
  return out
})
const latestMessage = computed(() => allMessages.value.find(m => m.id === latestMessageId.value) ?? null)
const threadTags = computed(() => [...new Set(allMessages.value.flatMap(m => m.tags))])

async function applyThreadTag(tag: string) {
  await invoke('modify_thread_tag', { threadIds: [props.threadId], tag, action: 'add' })
  allMessages.value.forEach(m => { if (!m.tags.includes(tag)) m.tags = [...m.tags, tag] })
}

// --- Sourdine ---
const isMuted = computed(() => threadTags.value.includes('muted'))
const muteBusy = ref(false)
const muteError = ref('')

async function toggleMute() {
  const mute = !isMuted.value
  muteBusy.value = true
  muteError.value = ''
  try {
    await invoke('set_thread_muted', { threadIds: [props.threadId], muted: mute })
    allMessages.value.forEach(m => {
      m.tags = mute ? [...new Set([...m.tags.filter(t => t !== 'inbox'), 'muted'])] : m.tags.filter(t => t !== 'muted')
    })
  } catch (e) {
    muteError.value = String(e)
  } finally {
    muteBusy.value = false
  }
}

const taskPrefill = ref<{ taskName?: string; due?: string } | null>(null)
const eventPrefill = ref<{ summary?: string; start?: string; end?: string | null; location?: string | null } | null>(null)
const openTask = (p: { taskName: string; due?: string }) => { taskPrefill.value = p }
const openEvent = (p: { summary: string; start: string; end: string | null; location: string | null }) => { eventPrefill.value = p }

onMounted(async () => {
  await nextTick()
  const id = latestMessageId.value
  if (!id || !threadRoot.value) return
  threadRoot.value
    .querySelector(`[data-message-id="${CSS.escape(id)}"]`)
    ?.scrollIntoView({ block: 'start' })
})

// --- Sélection dans le thread, proposée au copilote comme contexte ---
// Cliquer dans le champ du copilote déplace la sélection du document : on ne réagit donc
// qu'aux sélections faites dans le thread (une sélection vide dans le thread l'efface).
const threadRoot = ref<HTMLElement | null>(null)
const threadSelection = ref<CopilotSelection | null>(null)

const onSelectionChange = () => {
  const sel = window.getSelection()
  const root = threadRoot.value
  if (!sel || !root || !sel.anchorNode || !root.contains(sel.anchorNode)) return
  // Le copilote fait partie du thread : ignorer les sélections dans ses propres champs.
  const anchorEl = sel.anchorNode instanceof Element ? sel.anchorNode : sel.anchorNode.parentElement
  if (anchorEl?.closest('input, textarea, [data-copilot]')) return
  const text = sel.toString()
  threadSelection.value = text.trim() ? { text } : null
}

onMounted(() => document.addEventListener('selectionchange', onSelectionChange))
onUnmounted(() => document.removeEventListener('selectionchange', onSelectionChange))



const formatThreadsForLlm: (threads: ThreadDto[])=> string =  (threads: ThreadDto[]) =>{
  const output: string[] = [];

  // Fonction utilitaire pour nettoyer le HTML
  const stripHtml = (html: string): string => {
    if (!html) return '';
    const doc = new DOMParser().parseFromString(html, 'text/html');
    // textContent extrait le texte pur sans les balises
    return doc.body.textContent || doc.body.innerText || '';
  };

  // Fonction récursive pour traiter un message et ses réponses
  const processMessage = (message: MessageDto) => {
    // 1. Extraction du corps du texte (Priorité au textBody, fallback sur htmlBody converti)
    let bodyText = '';
    if (message.textBody && message.textBody.trim() !== '') {
      bodyText = message.textBody.trim();
    } else if (message.htmlBody) {
      bodyText = stripHtml(message.htmlBody).trim();
    }

    // 2. Formatage du message avec des séparateurs clairs pour le LLM
    const formattedMessage = `
--- DÉBUT DU MESSAGE ---
Sujet : ${message.subject || 'Sans objet'}
De : ${message.from}
À : ${message.to}
Date : ${message.date}

${bodyText}
--- FIN DU MESSAGE ---
`.trim();

    output.push(formattedMessage);

    // 3. Appel récursif pour traiter toutes les réponses de ce message
    if (message.replies && message.replies.length > 0) {
      for (const reply of message.replies) {
        processMessage(reply);
      }
    }
  };

  // Boucle principale sur tous les threads et leurs racines
  for (const thread of threads) {
    for (const rootMessage of thread.roots) {
      processMessage(rootMessage);
    }
  }


  // Concatène tous les messages séparés par 2 sauts de ligne
  return output.join('\n\n');
}

</script>