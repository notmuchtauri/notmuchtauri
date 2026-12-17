<template>
  <div class="mb-4 rounded-lg border p-4 text-sm" :class="tone.box" data-invitation>
    <div class="flex items-start gap-3">
      <div class="text-2xl leading-none" aria-hidden="true">📅</div>
      <div class="flex-1 min-w-0 space-y-1">
        <div class="text-xs font-semibold uppercase tracking-wide" :class="tone.label">{{ heading }}</div>
        <div class="text-base font-semibold text-gray-900 dark:text-zinc-100" :class="{ 'line-through': isCancel }">
          {{ invitation.summary }}
        </div>
        <div v-if="when" class="text-gray-700 dark:text-zinc-300 first-letter:uppercase">{{ when }}</div>
        <div v-if="invitation.location" class="text-gray-600 dark:text-zinc-400">📍 {{ invitation.location }}</div>
        <div v-if="invitation.organizer" class="text-gray-600 dark:text-zinc-400">
          Organisé par {{ personLabel(invitation.organizer) }}
        </div>
        <div v-if="isRequest && invitation.attendees.length" class="text-gray-500 dark:text-zinc-400 text-xs">
          {{ invitation.attendees.length }} participant{{ invitation.attendees.length > 1 ? 's' : '' }}
        </div>
        <div v-if="isRequest && invitation.recurring" class="text-gray-500 text-xs dark:text-zinc-400">
          Événement récurrent : la réponse vaut pour toute la série.
        </div>
      </div>
    </div>

    <div v-if="isRequest" class="mt-3 flex flex-wrap items-center gap-2">
      <button v-for="choice in choices" :key="choice.value" type="button"
        :disabled="sending"
        class="px-3 py-1.5 rounded-md border text-sm font-medium transition-colors disabled:opacity-50"
        :class="answer === choice.value ? choice.active : 'bg-white dark:bg-zinc-900 border-gray-300 dark:border-zinc-600 text-gray-700 dark:text-zinc-200 hover:bg-gray-50 dark:hover:bg-zinc-800'"
        @click="reply(choice.value)">
        {{ choice.label }}
      </button>
      <span v-if="sending" class="text-xs text-gray-500 dark:text-zinc-400">Envoi de la réponse…</span>
      <span v-else-if="notice" class="text-xs" :class="notice.error ? 'text-red-600 dark:text-red-400' : 'text-gray-600 dark:text-zinc-400'">
        {{ notice.text }}
      </span>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, type PropType } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { IcsPerson, InvitationDto } from '../types'
import { formatIcsRange } from '../utils/icsTime'

type PartStat = 'ACCEPTED' | 'TENTATIVE' | 'DECLINED'

const props = defineProps({
  invitation: { type: Object as PropType<InvitationDto>, required: true },
  messageId: { type: String, required: true },
  tags: { type: Array as PropType<string[]>, default: () => [] },
})
const emit = defineEmits<{ (e: 'answered', partstat: PartStat): void }>()

const TAGS: Record<PartStat, string> = {
  ACCEPTED: 'invitation-accepted',
  TENTATIVE: 'invitation-tentative',
  DECLINED: 'invitation-declined',
}
const choices: { value: PartStat; label: string; active: string }[] = [
  { value: 'ACCEPTED', label: 'Accepter', active: 'bg-green-600 border-green-600 text-white' },
  { value: 'TENTATIVE', label: 'Peut-être', active: 'bg-amber-500 border-amber-500 text-white' },
  { value: 'DECLINED', label: 'Refuser', active: 'bg-red-600 border-red-600 text-white' },
]
const LABELS: Record<string, string> = {
  ACCEPTED: 'a accepté', TENTATIVE: 'a accepté provisoirement', DECLINED: 'a refusé',
  DELEGATED: 'a délégué', 'NEEDS-ACTION': "n'a pas encore répondu",
}

const isRequest = computed(() => props.invitation.method === 'REQUEST')
const isCancel = computed(() => props.invitation.method === 'CANCEL')

const answer = ref<PartStat | null>(
  (Object.keys(TAGS) as PartStat[]).find(p => props.tags.includes(TAGS[p])) ?? null,
)
const sending = ref(false)
const notice = ref<{ text: string; error: boolean } | null>(null)

const personLabel = (p: IcsPerson) => (p.name ? `${p.name} <${p.email}>` : p.email)

const heading = computed(() => {
  const inv = props.invitation
  switch (inv.method) {
    case 'REQUEST': return inv.sequence > 0 ? 'Invitation (mise à jour)' : 'Invitation'
    case 'CANCEL': return 'Événement annulé'
    case 'REPLY': {
      const a = inv.attendees[0]
      if (!a) return "Réponse à l'invitation"
      return `${a.name || a.email} ${LABELS[a.partstat ?? ''] ?? 'a répondu'}`
    }
    default: return 'Événement'
  }
})

const tone = computed(() => isCancel.value
  ? { box: 'bg-red-50 border-red-200 dark:bg-red-950/30 dark:border-red-900', label: 'text-red-700' }
  : { box: 'bg-blue-50 border-blue-200 dark:bg-blue-950/30 dark:border-blue-900', label: 'text-blue-700' })

const when = computed(() => formatIcsRange(props.invitation.start, props.invitation.end))

async function reply(partstat: PartStat) {
  sending.value = true
  notice.value = null
  try {
    const sent = await invoke<boolean>('reply_to_invitation', {
      messageId: props.messageId,
      partId: props.invitation.partId,
      partstat,
    })
    answer.value = partstat
    emit('answered', partstat)
    notice.value = {
      text: sent ? "Réponse envoyée à l'organisateur." : "Pas de réseau : réponse placée dans la boîte d'envoi.",
      error: false,
    }
  } catch (e) {
    notice.value = { text: `Échec de l'envoi : ${e}`, error: true }
  } finally {
    sending.value = false
  }
}
</script>
