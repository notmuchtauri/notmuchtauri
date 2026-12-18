import { ref } from 'vue'
import type { Contact } from '../types'

/** Incrémenté à chaque modification du carnet, pour que les vues se rechargent. */
export const contactsVersion = ref(0)

export function emptyContact(): Contact {
  return { id: '', uid: '', fullName: '', emails: [], phones: [], org: '', title: '', note: '' }
}

/** Nom affiché d'un champ From : `"Nom" <a@b>` → `Nom` ; vide sans nom. */
export function displayNameOf(field: string | null | undefined): string {
  const text = (field ?? '').trim()
  const m = text.match(/^(.*?)\s*<[^<>]+>\s*$/)
  return m ? m[1].replace(/^"(.*)"$/, '$1').trim() : ''
}

/** Adresse au format d'un destinataire : `Nom <a@b>`, nom entre guillemets si besoin. */
export function recipientOf(name: string, email: string): string {
  const n = name.trim()
  if (!n || n === email) return email
  return /[",;<>@()]/.test(n) ? `"${n.replace(/["\\]/g, '')}" <${email}>` : `${n} <${email}>`
}
