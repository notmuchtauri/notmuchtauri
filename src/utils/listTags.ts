/** Tags posés automatiquement par notmuch ou l'application : rien à montrer dans la liste. */
const SYSTEM_TAGS = new Set([
  'inbox', 'unread', 'attachment', 'replied', 'signed', 'encrypted', 'sent', 'draft',
  'passed', 'flagged', 'muted', 'deleted', 'spam', 'new',
])

export interface TagChip { tag: string; label: string; list: boolean }

/** Étiquettes à afficher pour un fil : listes de diffusion et tags de l'utilisateur. */
export function visibleTags(tags: string[]): TagChip[] {
  return tags
    .filter(t => !SYSTEM_TAGS.has(t))
    .map(t => t.startsWith('lists/')
      ? { tag: t, label: t.slice('lists/'.length), list: true }
      : { tag: t, label: t, list: false })
}
