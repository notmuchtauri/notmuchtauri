import DOMPurify from 'dompurify'

/**
 * Prépare le HTML d'un message pour l'affichage :
 * - garde les <style> du <head> (sinon perdus en ne gardant que le <body>) ;
 * - nettoie avec DOMPurify (pas de script, formulaire, cadre ni feuille distante) ;
 * - force l'ouverture des liens hors de l'application.
 */
export function sanitizeEmailHtml(html: string): string {
  if (!html) return ''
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
  for (const a of out.querySelectorAll('a[href]')) {
    a.setAttribute('target', '_blank')
    a.setAttribute('rel', 'noopener noreferrer')
  }
  return out.body.innerHTML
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
