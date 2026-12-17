<template>
  <Teleport to="body">
    <div role="dialog" aria-modal="true" aria-label="Raccourcis clavier"
      class="fixed inset-0 z-[120] flex items-center justify-center p-4 bg-gray-900/50"
      @click.self="emit('close')">
      <div class="w-full max-w-2xl max-h-[85vh] overflow-y-auto bg-white dark:bg-zinc-900 rounded-lg shadow-2xl p-6 text-sm">
        <div class="flex items-center justify-between mb-4">
          <h2 class="text-lg font-semibold text-gray-800 dark:text-zinc-100">Raccourcis clavier</h2>
          <button type="button" class="text-gray-500 hover:text-gray-700 dark:text-zinc-400" title="Fermer (Échap)" @click="emit('close')">✕</button>
        </div>
        <div class="grid sm:grid-cols-2 gap-x-8 gap-y-5">
          <section v-for="group in groups" :key="group.name">
            <h3 class="text-xs font-semibold uppercase tracking-wider text-gray-500 mb-2 dark:text-zinc-400">{{ group.name }}</h3>
            <dl class="space-y-1.5">
              <div v-for="item in group.items" :key="item.description" class="flex items-center justify-between gap-4">
                <dt class="text-gray-700 dark:text-zinc-300">{{ item.description }}</dt>
                <dd class="flex gap-1 shrink-0">
                  <kbd v-for="k in item.keys" :key="k"
                    class="px-1.5 py-0.5 text-xs font-mono bg-gray-100 dark:bg-zinc-800 border border-gray-300 dark:border-zinc-600 rounded">{{ k }}</kbd>
                </dd>
              </div>
            </dl>
          </section>
        </div>
        <p class="mt-5 text-xs text-gray-500 dark:text-zinc-400">Les raccourcis d'une seule touche sont inactifs pendant la saisie dans un champ ou l'éditeur.</p>
      </div>
    </div>
  </Teleport>
</template>

<script setup lang="ts">
import { COMPOSER_SHORTCUTS, MOUSE_HINTS, SHORTCUTS } from '../composables/useKeyboardShortcuts'

const emit = defineEmits<{ (e: 'close'): void }>()

const order = ['Liste', 'Messages', 'Navigation', 'Général'] as const
const groups = order.map((name) => ({
  name,
  items: [
    ...SHORTCUTS.filter((s) => s.group === name).map(({ keys, description }) => ({ keys, description })),
    ...(name === 'Messages' ? COMPOSER_SHORTCUTS : []),
    ...(name === 'Liste' ? MOUSE_HINTS : []),
  ],
}))
</script>
