<template>
  <div data-email-html :data-mode="mode">
    <div v-if="appDark" class="flex justify-end mb-1">
      <button type="button" data-email-mode-toggle
        class="px-2 py-0.5 text-xs rounded-md border border-zinc-700 bg-zinc-800 text-zinc-300 hover:bg-zinc-700"
        :title="mode === 'light' ? 'Afficher ce message aux couleurs du thème sombre' : 'Afficher ce message sur fond clair, comme son auteur l\'a prévu'"
        @click="override = mode === 'light' ? 'dark' : 'light'">
        {{ mode === 'light' ? '🌙 Thème sombre' : '☀️ Fond clair' }}
      </button>
    </div>
    <!-- Cadre du message : contient tout ce que le message affiche (positions fixes comprises) et le rogne. -->
    <div ref="host" data-email-frame
      style="display: block; position: relative; contain: layout paint; isolation: isolate; overflow: hidden;"></div>
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { forceDarkColors, hasOwnColors, sanitizeEmailHtml } from '../utils/emailHtml'
import type { HtmlDarkPref } from '../types'

const props = defineProps<{ html: string; pref?: HtmlDarkPref | null }>()

// Le thème de l'application suit celui du système (classes `dark:` de Tailwind).
const media = window.matchMedia('(prefers-color-scheme: dark)')
const appDark = ref(media.matches)
const onSchemeChange = (e: MediaQueryListEvent) => { appDark.value = e.matches }

const clean = computed(() => sanitizeEmailHtml(props.html))
const styled = computed(() => hasOwnColors(clean.value))
const override = ref<'light' | 'dark' | null>(null)

// light : le message tel que son auteur l'a conçu, sur fond blanc.
// dark : un message sans couleurs propres, aux couleurs du thème.
// forced : un message coloré dont les couleurs sont réécrites en sombre.
const mode = computed<'light' | 'dark' | 'forced'>(() => {
  if (!appDark.value) return 'light'
  const pref = props.pref ?? 'auto'
  const wanted = override.value ?? (pref === 'auto' ? (styled.value ? 'light' : 'dark') : pref)
  return wanted === 'dark' && styled.value ? 'forced' : wanted
})

const BASE_CSS = `
:host { display: block; position: relative; contain: layout paint; isolation: isolate; overflow: hidden; }
.root { font: 14px/1.6 Inter, system-ui, sans-serif; overflow-wrap: anywhere; overflow-x: auto; }
.root.light { background: #ffffff; color: #111827; }
.root.card { padding: 12px 16px; border-radius: 8px; }
.root.dark { background: transparent; color: #e4e4e7; }
/* :where() annule la spécificité : les styles du message gardent la main. */
:where(.root) img { max-width: 100%; height: auto; }
:where(.root) table { max-width: 100%; }
:where(.root) pre { white-space: pre-wrap; }
:where(.root) blockquote { border-left: 4px solid #d1d5db; margin: 0.5em 0; padding-left: 1em; color: #4b5563; }
:where(.root.light) a { color: #1d4ed8; }
:where(.root.dark) a { color: #93c5fd; }
:where(.root.dark) blockquote { border-left-color: #52525b; color: #a1a1aa; }
`

const host = ref<HTMLDivElement | null>(null)
let shadow: ShadowRoot | null = null

function render() {
  if (!shadow) return
  // En thème sombre, un message clair est posé sur une carte pour ne pas toucher les bords.
  const tone = mode.value === 'light' ? 'light' : 'dark'
  const classes = ['root', tone, appDark.value && tone === 'light' ? 'card' : ''].join(' ')
  shadow.innerHTML = `<style>${BASE_CSS}</style><div class="${classes}">${clean.value}</div>`
  if (mode.value === 'forced') forceDarkColors(shadow.querySelector<HTMLElement>('.root')!)
}

onMounted(() => {
  media.addEventListener('change', onSchemeChange)
  if (host.value) shadow = host.value.attachShadow({ mode: 'open' })
  render()
})
onBeforeUnmount(() => media.removeEventListener('change', onSchemeChange))

watch([clean, mode, appDark], render)
watch(() => props.html, () => { override.value = null })
</script>
