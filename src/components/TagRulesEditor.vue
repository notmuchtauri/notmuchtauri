<template>
  <section data-tag-rules>
    <div class="flex justify-between items-center mb-2 border-b pb-2 dark:border-zinc-800">
      <h3 class="text-sm font-semibold text-gray-500 uppercase tracking-wider dark:text-zinc-400">Règles de tri</h3>
      <button type="button" @click="addRule"
        class="text-xs flex items-center text-blue-600 hover:text-blue-700 bg-blue-50 px-2 py-1 rounded transition-colors dark:text-blue-400 dark:bg-blue-900/30">
        + Ajouter une règle
      </button>
    </div>
    <p class="text-xs text-gray-500 dark:text-zinc-400 mb-3">
      Appliquées dans l'ordre aux nouveaux messages après chaque synchronisation.
      Requête notmuch (ex. <code>from:newsletter@exemple.org</code>, <code>to:equipe@irisa.fr and subject:réunion</code>) ;
      tags séparés par des espaces ou des virgules.
    </p>

    <p v-if="!drafts.length" class="text-sm text-gray-500 italic dark:text-zinc-400">Aucune règle.</p>

    <div class="space-y-3">
      <div v-for="(draft, index) in drafts" :key="index" data-tag-rule
        class="p-3 bg-gray-50 dark:bg-zinc-800/50 border border-gray-200 dark:border-zinc-700 rounded-lg space-y-2"
        :class="{ 'opacity-60': !draft.enabled }">
        <div class="flex items-center gap-2">
          <input v-model="draft.enabled" type="checkbox" :title="draft.enabled ? 'Règle active' : 'Règle désactivée'" />
          <input v-model="draft.name" type="text" placeholder="Nom (facultatif)" class="form-input text-sm py-1 flex-1" />
          <button type="button" class="px-1 text-gray-500 hover:text-gray-700 disabled:opacity-30 dark:text-zinc-400" title="Monter" :disabled="index === 0" @click="move(index, -1)">↑</button>
          <button type="button" class="px-1 text-gray-500 hover:text-gray-700 disabled:opacity-30 dark:text-zinc-400" title="Descendre" :disabled="index === drafts.length - 1" @click="move(index, 1)">↓</button>
          <button type="button" class="px-1 text-gray-500 hover:text-red-500 dark:text-zinc-400" title="Supprimer cette règle" @click="remove(index)">✕</button>
        </div>
        <div>
          <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Si le message correspond à</label>
          <input v-model="draft.query" type="text" placeholder="from:x@exemple.org" class="form-input text-sm py-1 font-mono" @input="reset(index)" />
        </div>
        <div class="flex gap-2">
          <div class="flex-1">
            <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Ajouter les tags</label>
            <input v-model="draft.add" type="text" placeholder="projet" class="form-input text-sm py-1" @input="reset(index)" />
          </div>
          <div class="flex-1">
            <label class="block text-xs text-gray-500 dark:text-zinc-400 mb-1">Retirer les tags</label>
            <input v-model="draft.remove" type="text" placeholder="inbox" class="form-input text-sm py-1" @input="reset(index)" />
          </div>
        </div>

        <div class="flex flex-wrap items-center gap-2 text-xs">
          <button type="button" class="px-2 py-1 rounded border border-gray-300 hover:bg-white dark:hover:bg-zinc-800 disabled:opacity-50 dark:border-zinc-700"
            :disabled="state(index).busy" @click="test(index)">Tester</button>
          <template v-if="state(index).preview">
            <span class="text-gray-600 dark:text-zinc-300">
              {{ fmt(state(index).preview!.matching) }} message{{ state(index).preview!.matching > 1 ? 's' : '' }} correspondent,
              {{ fmt(state(index).preview!.toChange) }} seraient modifiés.
            </span>
            <button v-if="state(index).preview!.toChange && !state(index).confirming" type="button"
              class="px-2 py-1 rounded border border-amber-300 text-amber-800 bg-amber-50 hover:bg-amber-100 dark:border-amber-800 dark:text-amber-300 dark:bg-amber-900/30 dark:hover:bg-amber-900/50"
              @click="state(index).confirming = true">Appliquer aux messages existants…</button>
            <template v-if="state(index).confirming">
              <span class="text-amber-800 dark:text-amber-300">Modifier {{ fmt(state(index).preview!.toChange) }} messages ?</span>
              <button type="button" class="px-2 py-1 rounded bg-amber-600 text-white disabled:opacity-60" :disabled="state(index).busy" @click="applyExisting(index)">
                {{ state(index).busy ? 'En cours…' : 'Confirmer' }}
              </button>
              <button type="button" class="px-2 py-1 rounded border border-gray-300 dark:border-zinc-700" :disabled="state(index).busy" @click="state(index).confirming = false">Annuler</button>
            </template>
          </template>
          <span v-if="state(index).message" class="text-green-700 dark:text-green-400">{{ state(index).message }}</span>
          <span v-if="state(index).error" class="text-red-600 dark:text-red-400">{{ state(index).error }}</span>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { reactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import type { RulePreview } from '../types'
import { toRule, type RuleDraft } from '../utils/tagRules'

const drafts = defineModel<RuleDraft[]>({ required: true })

interface RowState {
  busy: boolean
  preview?: RulePreview
  confirming: boolean
  message?: string
  error?: string
}

// Per-row state, kept apart from the drafts that get saved.
const states = reactive(new WeakMap<RuleDraft, RowState>())
function state(index: number): RowState {
  const draft = drafts.value[index]
  if (!states.has(draft)) states.set(draft, { busy: false, confirming: false })
  return states.get(draft)!
}

const numberFormat = new Intl.NumberFormat('fr-FR')
const fmt = (n: number) => numberFormat.format(n)

function addRule() {
  drafts.value.push({ name: '', query: '', add: '', remove: '', enabled: true })
}

function remove(index: number) {
  drafts.value.splice(index, 1)
}

function move(index: number, delta: number) {
  const [draft] = drafts.value.splice(index, 1)
  drafts.value.splice(index + delta, 0, draft)
}

/** Editing the rule makes the last preview stale. */
function reset(index: number) {
  const s = state(index)
  Object.assign(s, { preview: undefined, confirming: false, message: undefined, error: undefined })
}

async function test(index: number) {
  const s = state(index)
  reset(index)
  s.busy = true
  try {
    s.preview = await invoke<RulePreview>('preview_tag_rule', { rule: toRule(drafts.value[index]) })
  } catch (e) {
    s.error = String(e)
  } finally {
    s.busy = false
  }
}

async function applyExisting(index: number) {
  const s = state(index)
  s.busy = true
  try {
    const changed = await invoke<number>('apply_tag_rule', { rule: toRule(drafts.value[index]) })
    Object.assign(s, { preview: undefined, confirming: false, message: `${fmt(changed)} message${changed > 1 ? 's' : ''} modifié${changed > 1 ? 's' : ''}.` })
  } catch (e) {
    s.error = String(e)
  } finally {
    s.busy = false
  }
}
</script>
