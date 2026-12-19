import { onMounted, onUnmounted } from 'vue'

/**
 * In-window keyboard shortcuts. One table drives both the key handler and the
 * help panel (`?`), so the two can never disagree.
 */
export type ShortcutAction =
  | 'next' | 'previous' | 'open' | 'toggleSelection' | 'selectAll'
  | 'delete' | 'spam' | 'toggleRead' | 'toggleMute' | 'compose'
  | 'reply' | 'replyAll' | 'forward' | 'forwardAttachment'
  | 'focusSearch' | 'closeTab' | 'nextTab' | 'previousTab'
  | 'escape' | 'help' | 'zoomIn' | 'zoomOut' | 'zoomReset'

export interface Shortcut {
  action: ShortcutAction
  /** Labels shown in the help panel. */
  keys: string[]
  description: string
  group: 'Liste' | 'Messages' | 'Navigation' | 'Général'
  match: (e: KeyboardEvent) => boolean
  /** Also active while typing in a field or the editor. */
  inInputs?: boolean
}

const plain = (e: KeyboardEvent) => !e.ctrlKey && !e.metaKey && !e.altKey
const mod = (e: KeyboardEvent) => (e.ctrlKey || e.metaKey) && !e.altKey
const key = (...keys: string[]) => (e: KeyboardEvent) => plain(e) && keys.includes(e.key)

export const SHORTCUTS: Shortcut[] = [
  { action: 'next', keys: ['j', '↓'], description: 'Fil suivant', group: 'Liste', match: key('j', 'ArrowDown') },
  { action: 'previous', keys: ['k', '↑'], description: 'Fil précédent', group: 'Liste', match: key('k', 'ArrowUp') },
  { action: 'open', keys: ['Entrée', 'o'], description: 'Ouvrir le fil', group: 'Liste', match: key('Enter', 'o') },
  { action: 'toggleSelection', keys: ['x'], description: 'Ajouter / retirer le fil de la sélection', group: 'Liste', match: key('x') },
  { action: 'selectAll', keys: ['Ctrl+A'], description: 'Tout sélectionner', group: 'Liste', match: (e) => mod(e) && !e.shiftKey && e.key.toLowerCase() === 'a' },
  { action: 'delete', keys: ['#', 'Suppr'], description: 'Supprimer la sélection', group: 'Messages', match: key('#', 'Delete') },
  { action: 'spam', keys: ['!'], description: 'Marquer la sélection comme spam', group: 'Messages', match: key('!') },
  { action: 'toggleRead', keys: ['u'], description: 'Marquer comme lu / non lu', group: 'Messages', match: key('u') },
  { action: 'toggleMute', keys: ['m'], description: 'Mettre en sourdine / réactiver (sélection, sinon fil courant)', group: 'Messages', match: key('m') },
  { action: 'compose', keys: ['c', 'Ctrl+N'], description: 'Nouveau message', group: 'Messages', match: (e) => key('c')(e) || (mod(e) && !e.shiftKey && e.key.toLowerCase() === 'n') },
  { action: 'reply', keys: ['r'], description: 'Répondre (fil ouvert)', group: 'Messages', match: key('r') },
  { action: 'replyAll', keys: ['a'], description: 'Répondre à tous (fil ouvert)', group: 'Messages', match: key('a') },
  { action: 'forward', keys: ['f'], description: 'Transférer (fil ouvert)', group: 'Messages', match: key('f') },
  { action: 'forwardAttachment', keys: ['Maj+F'], description: 'Transférer en pièce jointe (fil ouvert)', group: 'Messages', match: key('F') },
  { action: 'focusSearch', keys: ['/'], description: 'Aller à la recherche', group: 'Navigation', match: key('/') },
  { action: 'closeTab', keys: ['Ctrl+W'], description: "Fermer l'onglet", group: 'Navigation', match: (e) => mod(e) && e.key.toLowerCase() === 'w', inInputs: true },
  { action: 'nextTab', keys: ['Ctrl+Tab'], description: 'Onglet suivant', group: 'Navigation', match: (e) => mod(e) && !e.shiftKey && e.key === 'Tab', inInputs: true },
  { action: 'previousTab', keys: ['Ctrl+Maj+Tab'], description: 'Onglet précédent', group: 'Navigation', match: (e) => mod(e) && e.shiftKey && e.key === 'Tab', inInputs: true },
  { action: 'zoomIn', keys: ['Ctrl++'], description: 'Agrandir le texte des messages', group: 'Navigation', match: (e) => mod(e) && (e.key === '+' || e.key === '=') },
  { action: 'zoomOut', keys: ['Ctrl+−'], description: 'Réduire le texte des messages', group: 'Navigation', match: (e) => mod(e) && (e.key === '-' || e.key === '_') },
  { action: 'zoomReset', keys: ['Ctrl+0'], description: 'Taille de texte normale', group: 'Navigation', match: (e) => mod(e) && e.key === '0' },
  { action: 'escape', keys: ['Échap'], description: 'Fermer les menus et cette aide', group: 'Général', match: (e) => e.key === 'Escape', inInputs: true },
  { action: 'help', keys: ['?'], description: 'Afficher les raccourcis', group: 'Général', match: (e) => !e.ctrlKey && !e.metaKey && e.key === '?' },
]

/** Ctrl+Entrée to send is handled by the composer itself (one per tab). */
/** Gestes de souris, affichés dans l'aide avec les raccourcis de la liste. */
export const MOUSE_HINTS = [
  { keys: ['Double-clic', 'Clic du milieu'], description: 'Ouvrir le fil dans son propre onglet' },
  { keys: ['Double-clic', 'Clic du milieu'], description: "Garder l'onglet d'aperçu (titre en italique)" },
]

export const COMPOSER_SHORTCUTS = [{ keys: ['Ctrl+Entrée'], description: 'Envoyer le message (rédaction)' }]

export function isEditableTarget(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null
  if (!el || !el.closest) return false
  return !!el.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]')
}

/** A modal dialog (settings, PDF viewer, ICS/RTM forms…) owns the keyboard while open. */
const modalOpen = () => !!document.querySelector('[aria-modal="true"]')

export function findShortcut(e: KeyboardEvent, editable: boolean): Shortcut | undefined {
  return SHORTCUTS.find((s) => (!editable || s.inInputs) && s.match(e))
}

export function useKeyboardShortcuts(
  handlers: Partial<Record<ShortcutAction, () => void>>,
  options: { isHelpOpen?: () => boolean } = {},
) {
  const onKeydown = (e: KeyboardEvent) => {
    if (e.defaultPrevented || e.isComposing) return
    const helpOpen = options.isHelpOpen?.() ?? false
    // Any other modal owns the keyboard; the help panel only closes with Escape / ?.
    if (modalOpen() && !helpOpen) return
    const shortcut = findShortcut(e, isEditableTarget(e.target))
    if (helpOpen && shortcut && shortcut.action !== 'escape' && shortcut.action !== 'help') return
    // Enter on a focused button or link keeps its native behavior.
    if (shortcut?.action === 'open' && (e.target as HTMLElement | null)?.closest?.('button, a')) return
    const handler = shortcut && handlers[shortcut.action]
    if (!handler) return
    e.preventDefault()
    handler()
  }
  onMounted(() => window.addEventListener('keydown', onKeydown))
  onUnmounted(() => window.removeEventListener('keydown', onKeydown))
}
