<script setup lang="ts">
import { t } from '../i18n'
import type { AppConfig } from '../types'

const config = defineModel<AppConfig>('config', { required: true })

defineProps<{
  saving: boolean
}>()

defineEmits<{
  (e: 'save'): void
}>()
</script>

<template>
  <section class="rounded-2xl border border-slate-200/80 bg-white p-5 space-y-4 dark:border-zinc-800/80 dark:bg-zinc-900">
    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ov.fontSize') }}</span>
        <input
          v-model.number="config.overlay_font_size"
          type="number"
          min="8"
          max="72"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ov.opacity') }} ({{ Math.round(config.overlay_opacity * 100) }}%)</span>
        <input
          v-model.number="config.overlay_opacity"
          type="range"
          min="0.05"
          max="1"
          step="0.05"
          class="w-full accent-emerald-500"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ov.hotkeyToggle') }}</span>
        <input
          v-model="config.hotkey_toggle"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ov.hotkeyRegion') }}</span>
        <input
          v-model="config.hotkey_select_region"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
    </div>

    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>{{ t('ov.enableOverlay') }}</span>
        <input v-model="config.overlay_enabled" type="checkbox" class="accent-emerald-500" />
      </label>
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>{{ t('ov.showHud') }}</span>
        <input v-model="config.show_latency_hud" type="checkbox" class="accent-emerald-500" />
      </label>
    </div>

    <div class="flex justify-end pt-2">
      <button
        type="button"
        class="rounded-xl bg-emerald-500 px-4 py-2 text-xs font-medium text-white hover:bg-emerald-600"
        :disabled="saving"
        @click="$emit('save')"
      >
        {{ t('ov.save') }}
      </button>
    </div>
  </section>
</template>
