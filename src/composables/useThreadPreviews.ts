import { reactive, type Directive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { Message } from '../types'

interface Preview { id: string; text: string }

const BATCH = 25

/**
 * Aperçu (début du dernier message) des fils visibles dans la liste.
 * Les lignes s'inscrivent avec la directive `v-preview="msg"` ; seules celles
 * qui entrent à l'écran sont demandées, par lots, au backend (qui garde un cache).
 */
export function useThreadPreviews(getRoot: () => HTMLElement | null) {
  /** Clé `id:version` → texte. */
  const texts = reactive(new Map<string, string>())
  const pending = new Map<string, { id: string; version: string }>()
  const asked = new Set<string>()
  const byElement = new WeakMap<Element, Message>()
  let timer: ReturnType<typeof setTimeout> | null = null
  let observer: IntersectionObserver | null = null

  const keyOf = (m: Message) => `${m.id}:${m.total ?? 0}-${m.timestamp ?? 0}`

  async function flush() {
    timer = null
    const batch = [...pending.entries()].slice(0, BATCH)
    batch.forEach(([k]) => pending.delete(k))
    if (pending.size) timer = setTimeout(flush, 0)
    if (!batch.length) return
    try {
      const result = await invoke<Preview[]>('thread_previews', { threads: batch.map(([, r]) => r) })
      const byId = new Map(result.map(p => [p.id, p.text]))
      for (const [k, r] of batch) texts.set(k, byId.get(r.id) ?? '')
    } catch {
      batch.forEach(([k]) => asked.delete(k))
    }
  }

  function request(m: Message) {
    const k = keyOf(m)
    if (asked.has(k)) return
    asked.add(k)
    pending.set(k, { id: m.id, version: k.slice(m.id.length + 1) })
    timer ??= setTimeout(flush, 50)
  }

  function ensureObserver() {
    if (observer) return observer
    observer = new IntersectionObserver(entries => {
      for (const e of entries) {
        const m = e.isIntersecting ? byElement.get(e.target) : undefined
        if (m) request(m)
      }
    }, { root: getRoot(), rootMargin: '300px 0px' })
    return observer
  }

  const vPreview: Directive<HTMLElement, Message> = {
    mounted(el, binding) { byElement.set(el, binding.value); ensureObserver().observe(el) },
    updated(el, binding) {
      if (binding.value !== binding.oldValue) {
        byElement.set(el, binding.value)
        observer?.unobserve(el); observer?.observe(el)
      }
    },
    unmounted(el) { observer?.unobserve(el) },
  }

  const preview = (m: Message) => texts.get(keyOf(m))

  return { preview, vPreview }
}
