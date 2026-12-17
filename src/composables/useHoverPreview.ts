import { onMounted, onUnmounted, reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { Message } from '../types'

/** Temps de survol d'une ligne avant d'afficher l'aperçu. */
export const HOVER_DELAY_MS = 1000
const WIDTH = 340

interface Preview { id: string; text: string }

/**
 * Aperçu d'un fil au survol prolongé d'une ligne de la liste : rien n'est
 * demandé au backend pour les lignes simplement traversées par la souris.
 * Se ferme à la sortie de la ligne, au défilement, au clic et au clavier.
 */
export function useHoverPreview() {
  const state = reactive({
    visible: false,
    msg: null as Message | null,
    text: null as string | null,
    loading: false,
    left: 0,
    top: 0,
  })
  const cache = new Map<string, string>()
  let timer: ReturnType<typeof setTimeout> | null = null
  let token = 0

  const keyOf = (m: Message) => `${m.id}:${m.total ?? 0}-${m.timestamp ?? 0}`

  function hide() {
    if (timer) { clearTimeout(timer); timer = null }
    token++
    state.visible = false
    state.msg = null
  }

  async function show(msg: Message, row: HTMLElement) {
    const rect = row.getBoundingClientRect()
    const fitsRight = rect.right + 8 + WIDTH <= window.innerWidth
    state.left = fitsRight ? rect.right + 8 : Math.max(8, rect.left + 24)
    state.top = Math.min(Math.max(8, rect.top), window.innerHeight - 220)
    state.msg = msg
    state.visible = true
    const key = keyOf(msg)
    const known = cache.get(key)
    if (known !== undefined) { state.text = known; state.loading = false; return }
    const mine = ++token
    state.text = null
    state.loading = true
    try {
      const [p] = await invoke<Preview[]>('thread_previews', {
        threads: [{ id: msg.id, version: key.slice(msg.id.length + 1) }],
      })
      cache.set(key, p?.text ?? '')
      if (mine === token) state.text = p?.text ?? ''
    } catch {
      if (mine === token) state.text = ''
    } finally {
      if (mine === token) state.loading = false
    }
  }

  function enter(msg: Message, row: EventTarget | null) {
    hide()
    if (!(row instanceof HTMLElement)) return
    timer = setTimeout(() => { timer = null; show(msg, row) }, HOVER_DELAY_MS)
  }

  onMounted(() => {
    window.addEventListener('scroll', hide, true)
    window.addEventListener('mousedown', hide, true)
    window.addEventListener('keydown', hide, true)
  })
  onUnmounted(() => {
    hide()
    window.removeEventListener('scroll', hide, true)
    window.removeEventListener('mousedown', hide, true)
    window.removeEventListener('keydown', hide, true)
  })

  return { hoverPreview: state, enter, leave: hide, WIDTH }
}
