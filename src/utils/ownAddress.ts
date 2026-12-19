import type { AccountConfig } from '../types'

/** Adresse e-mail d'un champ From/To : `Nom <a@b>`, `"Nom" <a@b>` ou `a@b`. */
export function emailOf(field: string | null | undefined): string {
  const text = (field ?? '').trim()
  const angle = text.match(/<([^<>\s]+@[^<>\s]+)>\s*$/)
  const email = angle ? angle[1] : text.replace(/^mailto:/i, '')
  return /^[^\s@<>,;"]+@[^\s@<>,;"]+$/.test(email) ? email.toLowerCase() : ''
}

/** Vrai si l'expéditeur est l'adresse d'un des comptes gérés par l'application. */
export function isOwnAddress(from: string | null | undefined, accounts: AccountConfig[] | null | undefined): boolean {
  const email = emailOf(from)
  return !!email && (accounts ?? []).some(a => emailOf(a.email) === email)
}
