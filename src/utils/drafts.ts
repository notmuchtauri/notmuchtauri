import type { AccountConfig } from '../types'

/** Requête notmuch des brouillons en cours. */
export const DRAFTS_QUERY = 'tag:draft and not tag:deleted'

/**
 * Dossier des brouillons d'un compte, relatif à la racine notmuch : celui des
 * réglages, sinon « Drafts » à côté du dossier d'envoi (Work/Sent → Work/Drafts).
 */
export function draftsFolderOf(account: Pick<AccountConfig, 'drafts_folder' | 'sent_folder'> | null | undefined,
  defaultSent?: string | null): string {
  const own = account?.drafts_folder?.trim()
  if (own) return own
  const sent = (account?.sent_folder || defaultSent || '').trim().replace(/^\/+|\/+$/g, '')
  const slash = sent.lastIndexOf('/')
  return slash > 0 ? `${sent.slice(0, slash)}/Drafts` : 'Drafts'
}
