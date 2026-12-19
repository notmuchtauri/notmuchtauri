<template>
  <div class="flex gap-2" :data-datetime-field="label">
    <input type="date" :value="datePart" :aria-label="`${label} : date`" required
      class="form-input text-sm py-1.5 flex-1 min-w-0" @change="onDate" />
    <select :value="timePart" :aria-label="`${label} : heure`" class="form-input text-sm py-1.5 w-24" @change="onTime">
      <option v-for="t in times" :key="t" :value="t">{{ t }}</option>
    </select>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'

/**
 * Date et heure locales au format `YYYY-MM-DDTHH:mm`, en deux contrôles :
 * `datetime-local` ne laisse pas éditer l'heure sous WebKitGTK (Tauri Linux).
 */
const model = defineModel<string>({ required: true })
defineProps<{ label: string }>()

const STEP_MINUTES = 15
const pad = (n: number) => String(n).padStart(2, '0')
const GRID = Array.from({ length: (24 * 60) / STEP_MINUTES }, (_, i) =>
  `${pad(Math.floor((i * STEP_MINUTES) / 60))}:${pad((i * STEP_MINUTES) % 60)}`)

const datePart = computed(() => model.value.slice(0, 10))
const timePart = computed(() => model.value.slice(11, 16) || '09:00')
/** Grille au quart d'heure, plus l'heure courante si elle tombe en dehors. */
const times = computed(() => (GRID.includes(timePart.value) ? GRID : [...GRID, timePart.value].sort()))

const onDate = (e: Event) => {
  const date = (e.target as HTMLInputElement).value
  if (/^\d{4}-\d{2}-\d{2}$/.test(date)) model.value = `${date}T${timePart.value}`
}
const onTime = (e: Event) => {
  model.value = `${datePart.value}T${(e.target as HTMLSelectElement).value}`
}
</script>
