import type { JSONContent } from '@tiptap/vue-3'

/**
 * Signatures : un bloc `<div data-signature>` dans l'éditeur, ouvert par le
 * séparateur standard « -- » (tiret, tiret, espace) que les autres clients
 * reconnaissent pour masquer la signature dans leurs réponses.
 */
export const SIGNATURE_DELIMITER = '-- '

/** Lignes d'une signature saisie dans les réglages, sans lignes vides finales. */
export function signatureLines(signature: string | null | undefined): string[] {
  const lines = (signature ?? '').replace(/\r\n?/g, '\n').split('\n').map(l => l.replace(/\s+$/, ''))
  while (lines.length && !lines[lines.length - 1]) lines.pop()
  while (lines.length && !lines[0]) lines.shift()
  return lines
}

const LINK = /(https?:\/\/[^\s<>"]+[^\s<>".,;:!?)\]]|[\w.+-]+@[\w-]+(?:\.[\w-]+)+)/g

/** Texte d'une ligne, avec les adresses web et e-mail en liens. */
function lineContent(line: string): JSONContent[] {
  const out: JSONContent[] = []
  let last = 0
  for (const m of line.matchAll(LINK)) {
    const at = m.index ?? 0
    if (at > last) out.push({ type: 'text', text: line.slice(last, at) })
    const href = m[0].includes('://') ? m[0] : `mailto:${m[0]}`
    out.push({ type: 'text', text: m[0], marks: [{ type: 'link', attrs: { href } }] })
    last = at + m[0].length
  }
  if (last < line.length) out.push({ type: 'text', text: line.slice(last) })
  return out
}

/** Bloc signature de l'éditeur, ou null si la signature est vide. */
export function signatureNode(signature: string | null | undefined): JSONContent | null {
  const lines = signatureLines(signature)
  if (!lines.length) return null
  // Un paragraphe, lignes séparées par <br> (comme Thunderbird) : pas d'espacement entre elles.
  const content: JSONContent[] = [{ type: 'text', text: SIGNATURE_DELIMITER }]
  for (const line of lines) content.push({ type: 'hardBreak' }, ...lineContent(line))
  return { type: 'signature', content: [{ type: 'paragraph', content }] }
}

/** Forme comparable d'un texte de signature (séparateur et espaces finaux ignorés). */
export function normalizeSignatureText(text: string): string {
  const lines = text.replace(/\r\n?/g, '\n').split('\n').map(l => l.replace(/[\s ]+$/, ''))
  if (lines[0] === '--') lines.shift()
  while (lines.length && !lines[0]) lines.shift()
  while (lines.length && !lines[lines.length - 1]) lines.pop()
  return lines.join('\n')
}

/** Vrai si le texte d'un bloc signature est encore celui de `signature` (non modifié). */
export function isUnchangedSignature(blockText: string, signature: string | null | undefined): boolean {
  return normalizeSignatureText(blockText) === signatureLines(signature).join('\n')
}

/**
 * Texte brut à envoyer : la ligne « -- » retrouve son espace final, que
 * l'éditeur ou un aller-retour HTML peut perdre (ou changer en espace insécable).
 */
export function normalizeDelimiter(text: string): string {
  return text.replace(/^--[  ]?$/gm, SIGNATURE_DELIMITER)
}
