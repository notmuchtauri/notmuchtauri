import DOMPurify from 'dompurify'

export interface SanitizeOptions {
  /** Charger les images et fonds distants (http, https, //…). Faux par défaut. */
  allowRemote?: boolean
}

export interface SanitizedEmail {
  html: string
  /** Nombre de ressources distantes retirées (0 si allowRemote). */
  blockedRemote: number
}

/**
 * Prépare le HTML d'un message pour l'affichage (voir sanitizeEmail) et ne
 * renvoie que le HTML. Les ressources distantes sont bloquées par défaut.
 */
export function sanitizeEmailHtml(html: string, options: SanitizeOptions = {}): string {
  return sanitizeEmail(html, options).html
}

/**
 * Prépare le HTML d'un message pour l'affichage :
 * - garde les <style> du <head> (sinon perdus en ne gardant que le <body>) ;
 * - nettoie avec DOMPurify (pas de script, formulaire, cadre ni feuille distante) ;
 * - filtre le CSS du message (feuilles et attributs style) : rien qui sorte de son cadre ;
 * - retire les images et fonds distants, sauf allowRemote (pixels de suivi) ;
 *   les images jointes (data:, cid:, blob:) restent ;
 * - force l'ouverture des liens hors de l'application.
 */
export function sanitizeEmail(html: string, options: SanitizeOptions = {}): SanitizedEmail {
  if (!html) return { html: '', blockedRemote: 0 }
  const allowRemote = !!options.allowRemote
  let blocked = 0
  const doc = new DOMParser().parseFromString(html, 'text/html')
  const headStyles = [...doc.head.querySelectorAll('style')].map(s => s.outerHTML).join('')
  const clean = DOMPurify.sanitize(headStyles + doc.body.innerHTML, {
    FORCE_BODY: true,
    ADD_TAGS: ['style'],
    ADD_ATTR: ['target'],
    FORBID_TAGS: ['script', 'iframe', 'frame', 'object', 'embed', 'form', 'input', 'button',
      'textarea', 'select', 'base', 'meta', 'link'],
  })
  const out = new DOMParser().parseFromString(`<body>${clean}</body>`, 'text/html')
  const onRemote = () => { blocked++ }
  for (const style of out.querySelectorAll('style')) {
    style.textContent = sanitizeMailCss(style.textContent || '', { allowRemote, onRemote })
  }
  for (const el of out.querySelectorAll<HTMLElement>('[style]')) {
    sanitizeDeclarations(el.style, { allowRemote, onRemote })
    if (!el.style.length) el.removeAttribute('style')
  }
  for (const el of out.body.querySelectorAll('*')) {
    for (const attr of REMOTE_ATTRS) {
      const value = el.getAttribute(attr)
      if (value === null || !loadsRemote(attr, value)) continue
      if ((attr === 'href' || attr === 'xlink:href') && LINK_TAGS.has(el.localName)) continue
      if (allowRemote) continue
      el.removeAttribute(attr)
      blocked++
    }
  }
  if (allowRemote) {
    // Les images chargées ne disent pas d'où vient la demande.
    for (const el of out.body.querySelectorAll('img, video, audio, source')) {
      el.setAttribute('referrerpolicy', 'no-referrer')
    }
  }
  for (const a of out.querySelectorAll('a[href]')) {
    a.setAttribute('target', '_blank')
    a.setAttribute('rel', 'noopener noreferrer')
  }
  return { html: out.body.innerHTML, blockedRemote: blocked }
}

/** Attributs qui font charger une ressource à l'affichage (pas les liens <a href>). */
const REMOTE_ATTRS = ['src', 'srcset', 'background', 'poster', 'href', 'xlink:href']
/** Éléments dont le href est un lien à suivre, pas une ressource chargée. */
const LINK_TAGS = new Set(['a', 'area'])
/** Sources locales : image jointe (data:, cid:, blob:) ou ancre interne. */
const LOCAL_SOURCE = /^\s*(data:|cid:|blob:|#|$)/i

/** Vrai si l'attribut d'un élément affiché va chercher une ressource hors du message. */
function loadsRemote(attr: string, value: string): boolean {
  if (attr === 'srcset') {
    return value.split(',').some(c => !LOCAL_SOURCE.test(c.trim().split(/\s+/)[0] ?? ''))
  }
  return !LOCAL_SOURCE.test(value)
}

/**
 * HTML d'un message repris dans l'éditeur (réponse, transfert, modifier) :
 * même nettoyage que l'affichage, sans les feuilles de style que l'éditeur ignore.
 */
export function sanitizeQuotedHtml(html: string): string {
  const out = new DOMParser().parseFromString(`<body>${sanitizeEmailHtml(html)}</body>`, 'text/html')
  out.querySelectorAll('style').forEach(s => s.remove())
  return out.body.innerHTML
}

// --- Filtrage du CSS d'un message -------------------------------------------

/** z-index au-delà duquel une valeur est ramenée : l'empilement reste interne au message. */
const MAX_Z_INDEX = 10
/** Ressources distantes dans le CSS : suivi de lecture et chargements imprévus. */
const REMOTE_URL = /url\((?![\s'"]*(?:data:|cid:|blob:))[^)]*\)|image-set\((?![\s'"]*(?:data:|cid:|blob:))\s*['"]/i
/** Sélecteurs qui visent le cadre du message ou le document hôte. */
const HOST_SELECTOR = /:host|::slotted|::part|:root/i

export interface CssOptions {
  /** Garder les url() distantes (images de fond). Faux par défaut. */
  allowRemote?: boolean
  /** Appelé pour chaque déclaration retirée parce qu'elle charge une ressource distante. */
  onRemote?: () => void
}

/** Nettoie une déclaration CSS (attribut style ou règle) en place. */
export function sanitizeDeclarations(style: CSSStyleDeclaration, options: CssOptions = {}) {
  for (const prop of [...style].reverse()) {
    const value = style.getPropertyValue(prop)
    const name = prop.toLowerCase()
    if (name === 'position' && /fixed|sticky/i.test(value)) style.removeProperty(prop)
    else if (name === 'z-index' && Number(value) > MAX_Z_INDEX) style.setProperty(prop, String(MAX_Z_INDEX))
    else if (name.startsWith('animation') || name === 'behavior' || name === '-moz-binding') style.removeProperty(prop)
    else if (REMOTE_URL.test(value) && !options.allowRemote) {
      style.removeProperty(prop)
      options.onRemote?.()
    }
  }
}

/**
 * Filtre une feuille de style de message avec l'analyseur CSS du navigateur :
 * retire @import, @font-face, @keyframes et les règles visant :host ou :root,
 * puis nettoie chaque déclaration (voir sanitizeDeclarations). Les @media et
 * @supports sont gardés et filtrés à l'intérieur.
 */
export function sanitizeMailCss(css: string, options: CssOptions = {}): string {
  if (!css.trim()) return ''
  const sheet = new CSSStyleSheet()
  try {
    sheet.replaceSync(css) // ignore déjà les @import
  } catch {
    return ''
  }
  const clean = (list: CSSRuleList, remove: (i: number) => void) => {
    for (let i = list.length - 1; i >= 0; i--) {
      const rule = list[i]
      if (rule instanceof CSSStyleRule) {
        if (HOST_SELECTOR.test(rule.selectorText)) remove(i)
        else sanitizeDeclarations(rule.style, options)
      } else if (rule instanceof CSSMediaRule || rule instanceof CSSSupportsRule) {
        clean(rule.cssRules, (j) => rule.deleteRule(j))
      } else {
        remove(i) // @import, @font-face, @keyframes, @page, @layer, @namespace…
      }
    }
  }
  clean(sheet.cssRules, (i) => sheet.deleteRule(i))
  return [...sheet.cssRules].map(r => r.cssText).join('\n')
}

const NEUTRAL = /^\s*(inherit|initial|unset|transparent|none|currentcolor)\s*(!important)?\s*$/i
const COLOR_DECL = /(?:^|[;{\s])(color|background(?:-color|-image)?)\s*:\s*([^;}]+)/gi

function declaresColor(css: string): boolean {
  for (const m of css.matchAll(COLOR_DECL)) {
    if (!NEUTRAL.test(m[2])) return true
  }
  return false
}

/**
 * Vrai si le message choisit lui-même des couleurs (texte ou fond) :
 * il a été conçu pour un fond clair et doit être affiché tel quel.
 * Faux pour un message « nu », que l'on peut afficher aux couleurs du thème sombre.
 */
export function hasOwnColors(html: string): boolean {
  if (!html) return false
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, 'text/html')
  for (const style of doc.querySelectorAll('style')) {
    if (declaresColor(style.textContent || '')) return true
  }
  for (const el of doc.body.querySelectorAll('[bgcolor], [background], font[color], [style]')) {
    if (el.hasAttribute('bgcolor') || el.hasAttribute('background') || el.hasAttribute('color')) return true
    if (declaresColor(el.getAttribute('style') || '')) return true
  }
  return false
}

// --- Mode sombre forcé : réécriture des couleurs propres au message ---

type Rgba = [number, number, number, number]

let probe: CanvasRenderingContext2D | null = null
/** Convertit une couleur CSS calculée en [r, g, b, a] (0-255, alpha 0-1). */
export function parseColor(css: string): Rgba | null {
  const m = css.match(/^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/i)
  if (m) {
    const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4])
    return [+m[1], +m[2], +m[3], a]
  }
  if (!css || css === 'transparent') return [0, 0, 0, 0]
  probe ??= document.createElement('canvas').getContext('2d', { willReadFrequently: true })
  if (!probe) return null
  probe.clearRect(0, 0, 1, 1)
  probe.fillStyle = '#000'
  probe.fillStyle = css
  probe.fillRect(0, 0, 1, 1)
  const d = probe.getImageData(0, 0, 1, 1).data
  return [d[0], d[1], d[2], d[3] / 255]
}

function luminance([r, g, b]: Rgba | [number, number, number]): number {
  const lin = (v: number) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4 }
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

export function contrast(a: Rgba | [number, number, number], b: Rgba | [number, number, number]): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p)
  return (x + 0.05) / (y + 0.05)
}

function toHsl([r, g, b]: Rgba): [number, number, number] {
  r /= 255; g /= 255; b /= 255
  const max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2
  if (max === min) return [0, 0, l]
  const d = max - min
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min)
  const h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4
  return [h * 60, s, l]
}

function fromHsl(h: number, s: number, l: number): [number, number, number] {
  const k = (n: number) => (n + h / 30) % 12
  const a = s * Math.min(l, 1 - l)
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)))
  return [Math.round(f(0) * 255), Math.round(f(8) * 255), Math.round(f(4) * 255)]
}

const css = ([r, g, b]: [number, number, number]) => `rgb(${r}, ${g}, ${b})`

/** Fond clair → fond sombre de même teinte ; un fond déjà sombre ou saturé (bouton) est gardé. */
function darkBackground(c: Rgba): [number, number, number] {
  const [h, s, l] = toHsl(c)
  if (l <= 0.5) return [c[0], c[1], c[2]]
  return fromHsl(h, Math.min(s, 0.6), 0.1 + (1 - l) * 0.5)
}

/** Couleur de texte lisible (≥ 4,5:1) sur `bg`, de même teinte que l'originale. */
function readableText(c: Rgba, bg: [number, number, number]): [number, number, number] {
  const own: [number, number, number] = [c[0], c[1], c[2]]
  if (contrast(own, bg) >= 4.5) return own
  const [h, s] = toHsl(c)
  for (let l = Math.max(0.6, 1 - toHsl(c)[2]); l <= 1.0001; l += 0.04) {
    const t = fromHsl(h, s, Math.min(l, 1))
    if (contrast(t, bg) >= 4.5) return t
  }
  return [244, 244, 245]
}

/** Fond de la carte sombre sur laquelle le message est affiché (zinc-900). */
export const DARK_CANVAS: [number, number, number] = [24, 24, 27]

/**
 * Réécrit les couleurs d'un message déjà affiché pour un rendu sombre lisible :
 * fonds clairs assombris (même teinte), textes et bordures éclaircis si besoin.
 * Les images ne sont pas touchées. Les styles sont posés en ligne avec !important
 * pour l'emporter sur ceux du message.
 */
export function forceDarkColors(root: HTMLElement): void {
  const els = [root, ...root.querySelectorAll<HTMLElement>('*')]
  const snapshot = els.map(el => {
    const s = getComputedStyle(el)
    return { bg: parseColor(s.backgroundColor), fg: parseColor(s.color), border: parseColor(s.borderTopColor), hasBorder: parseFloat(s.borderTopWidth) > 0 }
  })
  const effective = new Map<Element, [number, number, number]>()
  els.forEach((el, i) => {
    const { bg, fg, border, hasBorder } = snapshot[i]
    const parentBg = (el.parentElement && effective.get(el.parentElement)) || DARK_CANVAS
    let ownBg = parentBg
    if (el.tagName === 'IMG' || el.tagName === 'svg' || el.tagName === 'SVG') { effective.set(el, parentBg); return }
    if (bg && bg[3] > 0.5) {
      ownBg = darkBackground(bg)
      el.style.setProperty('background-color', css(ownBg), 'important')
    }
    effective.set(el, ownBg)
    if (fg) el.style.setProperty('color', css(readableText(fg, ownBg)), 'important')
    if (hasBorder && border && border[3] > 0 && toHsl(border)[2] > 0.6) {
      el.style.setProperty('border-color', css(darkBackground(border).map(v => Math.min(255, v + 30)) as [number, number, number]), 'important')
    }
  })
}
