import type { TagRule } from '../types'

/** A rule as edited in the settings: tags typed as free text. */
export interface RuleDraft {
  name: string
  query: string
  add: string
  remove: string
  enabled: boolean
}

/** "projet, +urgent  todo" → ["projet", "urgent", "todo"] (signs dropped, duplicates removed). */
export function parseTags(text: string): string[] {
  const tags = text.split(/[\s,;]+/).map(t => t.replace(/^[+-]+/, '').trim()).filter(Boolean)
  return [...new Set(tags)]
}

export function toRule(draft: RuleDraft): TagRule {
  return {
    name: draft.name.trim(),
    query: draft.query.trim(),
    add: parseTags(draft.add),
    remove: parseTags(draft.remove),
    enabled: draft.enabled,
  }
}

export function toDraft(rule: TagRule): RuleDraft {
  return {
    name: rule.name ?? '',
    query: rule.query,
    add: (rule.add ?? []).join(' '),
    remove: (rule.remove ?? []).join(' '),
    enabled: rule.enabled ?? true,
  }
}

/** A draft left completely empty (e.g. added then not filled) is not saved. */
export function isBlank(draft: RuleDraft): boolean {
  return !draft.name.trim() && !draft.query.trim() && !parseTags(draft.add).length && !parseTags(draft.remove).length
}
