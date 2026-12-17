import { ref, watch, type Ref } from 'vue'

/**
 * Display preferences of this window, kept in localStorage: they describe the
 * screen, not the mail setup, so they stay out of config.json.
 */
export type Density = 'comfortable' | 'compact'

export const PANE_DEFAULTS = { pane1: 256, pane2: 512 } as const
/** Message text sizes offered by A− / A+. */
export const MAIL_ZOOM_STEPS = [0.85, 1, 1.1, 1.2, 1.3] as const

function stored<T>(key: string, fallback: T, valid: (v: unknown) => v is T): Ref<T> {
  let initial = fallback
  try {
    const raw = localStorage.getItem(key)
    if (raw !== null) {
      const parsed: unknown = JSON.parse(raw)
      if (valid(parsed)) initial = parsed
    }
  } catch { /* stockage indisponible ou valeur corrompue : valeur par défaut */ }
  const r = ref(initial) as Ref<T>
  watch(r, (v) => { try { localStorage.setItem(key, JSON.stringify(v)) } catch { /* ignore */ } })
  return r
}

const isDensity = (v: unknown): v is Density => v === 'comfortable' || v === 'compact'
const isWidth = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v) && v >= 100 && v <= 2000
const isZoom = (v: unknown): v is number => typeof v === 'number' && (MAIL_ZOOM_STEPS as readonly number[]).includes(v)

// Partagé par toute la fenêtre.
export const density = stored<Density>('ui.density', 'comfortable', isDensity)
export const savedPane1 = stored<number>('ui.pane1Width', PANE_DEFAULTS.pane1, isWidth)
export const savedPane2 = stored<number>('ui.pane2Width', PANE_DEFAULTS.pane2, isWidth)
export const mailZoom = stored<number>('ui.mailZoom', 1, isZoom)

export function stepMailZoom(delta: 1 | -1) {
  const i = MAIL_ZOOM_STEPS.indexOf(mailZoom.value as (typeof MAIL_ZOOM_STEPS)[number])
  const next = Math.min(MAIL_ZOOM_STEPS.length - 1, Math.max(0, (i < 0 ? 1 : i) + delta))
  mailZoom.value = MAIL_ZOOM_STEPS[next]
}
export const resetMailZoom = () => { mailZoom.value = 1 }
