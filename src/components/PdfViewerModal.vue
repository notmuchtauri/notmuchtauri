<template>
  <Teleport to="body">
    <div role="dialog" aria-modal="true" class="fixed inset-0 z-[90] flex items-center justify-center bg-black/60" @click.self="close">
      <div class="flex flex-col w-[90vw] h-[90vh] bg-gray-100 dark:bg-zinc-900 rounded-lg shadow-2xl overflow-hidden">
        <!-- Barre d'outils -->
        <div class="flex items-center gap-2 px-3 py-2 bg-white dark:bg-zinc-800 border-b border-gray-200 dark:border-zinc-700 text-sm">
          <span class="font-medium truncate flex-1" :title="filename">{{ filename }}</span>

          <span v-if="pageCount" class="text-gray-500 tabular-nums dark:text-zinc-400">{{ currentPage }} / {{ pageCount }}</span>

          <div class="w-px h-4 bg-gray-300 dark:bg-zinc-600 mx-1"></div>
          <button type="button" class="toolbar-btn" title="Zoom arrière" @click="setScale(scale - 0.25)" :disabled="scale <= MIN_SCALE">−</button>
          <span class="w-12 text-center tabular-nums">{{ Math.round(scale * 100) }}%</span>
          <button type="button" class="toolbar-btn" title="Zoom avant" @click="setScale(scale + 0.25)" :disabled="scale >= MAX_SCALE">+</button>
          <button type="button" class="toolbar-btn" title="Ajuster à la largeur" @click="fitWidth">↔</button>

          <div class="w-px h-4 bg-gray-300 dark:bg-zinc-600 mx-1"></div>
          <button type="button" class="toolbar-btn" title="Ouvrir avec l'application par défaut" @click="emit('open-external')">Ouvrir</button>
          <button type="button" class="toolbar-btn" title="Enregistrer sous…" @click="emit('save')">Enregistrer</button>
          <button type="button" class="toolbar-btn" title="Fermer (Échap)" @click="close">✕</button>
        </div>

        <!-- Pages -->
        <div ref="scrollRef" class="flex-1 overflow-auto" @scroll="onScroll">
          <div v-if="loading" class="p-8 text-center text-gray-500 dark:text-zinc-400">Chargement du PDF…</div>
          <div v-else-if="error" class="p-8 text-center text-red-600 dark:text-red-400">{{ error }}</div>
          <div v-else class="flex flex-col items-center gap-4 py-4">
            <div v-for="page in pages" :key="page.number" :data-page="page.number"
              class="pdf-page bg-white shadow dark:bg-zinc-900"
              :style="{ width: page.width * scale + 'px', height: page.height * scale + 'px' }">
              <canvas :ref="el => setCanvas(page.number, el as HTMLCanvasElement | null)" class="block w-full h-full"></canvas>
            </div>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { getDocument, GlobalWorkerOptions, type PDFDocumentLoadingTask, type PDFDocumentProxy, type RenderTask } from 'pdfjs-dist'
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url'

GlobalWorkerOptions.workerSrc = workerUrl

const props = defineProps<{
  messageId: string
  partId: number
  filename: string
}>()

const emit = defineEmits<{
  (e: 'close'): void
  (e: 'open-external'): void
  (e: 'save'): void
}>()

const MIN_SCALE = 0.5
const MAX_SCALE = 4

interface PageInfo { number: number; width: number; height: number }

const loading = ref(true)
const error = ref<string | null>(null)
const pages = ref<PageInfo[]>([])
const pageCount = ref(0)
const currentPage = ref(1)
const scale = ref(1)
const scrollRef = ref<HTMLElement | null>(null)

let pdf: PDFDocumentProxy | null = null
let loadingTask: PDFDocumentLoadingTask | null = null
let observer: IntersectionObserver | null = null
const canvases = new Map<number, HTMLCanvasElement>()
const renderedAt = new Map<number, number>() // page -> scale it was rendered at
const renderTasks = new Map<number, RenderTask>()
const visible = new Set<number>()

const setCanvas = (n: number, el: HTMLCanvasElement | null) => {
  if (el) canvases.set(n, el)
  else canvases.delete(n)
}

async function renderPage(n: number) {
  const canvas = canvases.get(n)
  if (!pdf || !canvas || renderedAt.get(n) === scale.value) return
  renderTasks.get(n)?.cancel()
  const page = await pdf.getPage(n)
  const ratio = window.devicePixelRatio || 1
  const viewport = page.getViewport({ scale: scale.value * ratio })
  canvas.width = Math.floor(viewport.width)
  canvas.height = Math.floor(viewport.height)
  // Rendu canvas uniquement : pas de couche d'annotations interactive (liens, formulaires, scripts).
  const task = page.render({ canvas, viewport })
  renderTasks.set(n, task)
  try {
    await task.promise
    renderedAt.set(n, scale.value)
  } catch (e) {
    if ((e as Error)?.name !== 'RenderingCancelledException') throw e
  } finally {
    if (renderTasks.get(n) === task) renderTasks.delete(n)
  }
}

function observePages() {
  observer?.disconnect()
  observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const n = Number((entry.target as HTMLElement).dataset.page)
      if (entry.isIntersecting) {
        visible.add(n)
        renderPage(n)
      } else {
        visible.delete(n)
      }
    }
  }, { root: scrollRef.value, rootMargin: '400px 0px' })
  scrollRef.value?.querySelectorAll('.pdf-page').forEach((el) => observer!.observe(el))
}

function onScroll() {
  const root = scrollRef.value
  if (!root) return
  const middle = root.scrollTop + root.clientHeight / 2
  for (const el of root.querySelectorAll<HTMLElement>('.pdf-page')) {
    if (el.offsetTop + el.offsetHeight >= middle) {
      currentPage.value = Number(el.dataset.page)
      break
    }
  }
}

function setScale(value: number) {
  const next = Math.min(MAX_SCALE, Math.max(MIN_SCALE, Math.round(value * 100) / 100))
  if (next === scale.value) return
  scale.value = next
  nextTick(() => visible.forEach((n) => renderPage(n)))
}

function fitWidth() {
  const root = scrollRef.value
  const widest = Math.max(...pages.value.map((p) => p.width))
  if (root && widest > 0) setScale((root.clientWidth - 48) / widest)
}

function close() {
  emit('close')
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.stopPropagation()
    close()
  }
}

onMounted(async () => {
  window.addEventListener('keydown', onKeydown, true)
  try {
    const bytes = await invoke<ArrayBuffer>('get_message_part_bytes', {
      messageId: props.messageId,
      partId: props.partId,
    })
    loadingTask = getDocument({
      data: new Uint8Array(bytes),
      // Ressources servies localement par Vite (voir vite.config.ts) : aucun accès réseau.
      wasmUrl: '/pdfjs/wasm/',
      cMapUrl: '/pdfjs/cmaps/',
      standardFontDataUrl: '/pdfjs/standard_fonts/',
      iccUrl: '/pdfjs/iccs/',
      enableXfa: false,
    })
    pdf = await loadingTask.promise
    pageCount.value = pdf.numPages
    const infos: PageInfo[] = []
    for (let n = 1; n <= pdf.numPages; n++) {
      const vp = (await pdf.getPage(n)).getViewport({ scale: 1 })
      infos.push({ number: n, width: vp.width, height: vp.height })
    }
    pages.value = infos
    loading.value = false
    await nextTick()
    fitWidth()
    observePages()
  } catch (e) {
    loading.value = false
    error.value = `Impossible d'afficher ce PDF : ${e instanceof Error ? e.message : String(e)}`
  }
})

onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown, true)
  observer?.disconnect()
  renderTasks.forEach((t) => t.cancel())
  // Libère le worker et la mémoire du document.
  loadingTask?.destroy()
})
</script>

<style scoped>
.toolbar-btn {
  padding: 0.25rem 0.5rem;
  border-radius: 0.25rem;
  color: rgb(55 65 81);
}
.toolbar-btn:hover:not(:disabled) {
  background-color: rgb(229 231 235);
}
.toolbar-btn:disabled {
  opacity: 0.4;
}
</style>
