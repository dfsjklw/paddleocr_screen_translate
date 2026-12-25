<script setup lang="ts">
import { Crop, RefreshCw, X } from 'lucide-vue-next'
import { t } from '../i18n'
import type { AppConfig, CameraDevice } from '../types'

const config = defineModel<AppConfig>('config', { required: true })

defineProps<{
  saving: boolean
  cameraDevices: CameraDevice[]
}>()

defineEmits<{
  (e: 'save'): void
  (e: 'refresh-cameras'): void
  (e: 'select-region'): void
  (e: 'clear-region'): void
}>()
</script>

<template>
  <section class="rounded-2xl border border-slate-200/80 bg-white p-5 space-y-4 dark:border-zinc-800/80 dark:bg-zinc-900">
    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ocr.backend') }}</span>
        <select
          v-model="config.ocr_backend"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        >
          <option value="openvino_cpu">{{ t('ocr.backendOv') }}</option>
          <option value="onnx_directml">{{ t('ocr.backendDml') }}</option>
          <option value="onnx_cpu">{{ t('ocr.backendCpu') }}</option>
        </select>
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ocr.maxSide') }}</span>
        <input
          v-model.number="config.ocr_max_side"
          type="number"
          min="320"
          max="4096"
          step="64"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ocr.confThresh') }}</span>
        <input
          v-model.number="config.confidence_threshold"
          type="number"
          min="0.05"
          max="0.99"
          step="0.05"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ocr.batchSize') }}</span>
        <input
          v-model.number="config.rec_batch_num"
          type="number"
          min="1"
          max="64"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ocr.captureBackend') }}</span>
        <select
          v-model="config.capture_backend"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        >
          <option value="auto">{{ t('ocr.capAuto') }}</option>
          <option value="wgc">{{ t('ocr.capWgc') }}</option>
          <option value="gdi">{{ t('ocr.capGdi') }}</option>
          <option value="wgc_border">{{ t('ocr.capWgcBorder') }}</option>
          <option value="directshow">{{ t('ocr.capDshow') }}</option>
        </select>
      </label>

      <label v-if="config.capture_backend !== 'directshow'" class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ocr.targetWindow') }}</span>
        <input
          v-model="config.target_window"
          :placeholder="t('ocr.targetPlaceholder')"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>

      <div v-else class="space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('ocr.cameraDevice') }}</span>
        <div class="flex gap-2">
          <select
            v-model.number="config.camera_device_index"
            class="flex-1 rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
          >
            <option v-if="!cameraDevices.length" :value="0">{{ t('ocr.noDevices') }}</option>
            <option v-for="dev in cameraDevices" :key="dev.index" :value="dev.index">
              #{{ dev.index }} · {{ dev.name }}
            </option>
          </select>
          <button
            type="button"
            class="inline-flex shrink-0 items-center gap-1 rounded-xl border border-slate-200 px-3 py-2 text-xs font-medium hover:bg-slate-100 dark:border-zinc-700 dark:hover:bg-zinc-800"
            @click="$emit('refresh-cameras')"
          >
            <RefreshCw class="h-3.5 w-3.5" />
            <span>{{ t('ocr.refreshDevices') }}</span>
          </button>
        </div>
      </div>
    </div>

    <!-- Capture Region selector -->
    <div class="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200/80 bg-slate-50 px-4 py-3 text-xs dark:border-zinc-800 dark:bg-zinc-950/60">
      <div>
        <span class="font-medium text-slate-700 dark:text-zinc-200">{{ t('ocr.regionLabel') }}：</span>
        <span v-if="config.capture_region" class="font-mono text-emerald-600 dark:text-emerald-400">
          ({{ config.capture_region.x }}, {{ config.capture_region.y }}) · {{ config.capture_region.width }} × {{ config.capture_region.height }}
        </span>
        <span v-else class="text-slate-500 dark:text-zinc-400">{{ t('ocr.regionFull') }}</span>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-xl bg-emerald-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-emerald-600"
          @click="$emit('select-region')"
        >
          <Crop class="h-3.5 w-3.5" />
          <span>{{ t('ocr.selectRegion') }}</span>
        </button>
        <button
          v-if="config.capture_region"
          type="button"
          class="inline-flex items-center gap-1 rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
          @click="$emit('clear-region')"
        >
          <X class="h-3.5 w-3.5" />
          <span>{{ t('ocr.clearRegion') }}</span>
        </button>
      </div>
    </div>

    <div class="grid grid-cols-1 gap-3 pt-1 sm:grid-cols-3">
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>{{ t('ocr.filterNoise') }}</span>
        <input v-model="config.filter_noise" type="checkbox" class="accent-emerald-500" />
      </label>
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>{{ t('ocr.mergeLines') }}</span>
        <input v-model="config.merge_wrapped_lines" type="checkbox" class="accent-emerald-500" />
      </label>
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>{{ t('ocr.skipStatic') }}</span>
        <input v-model="config.skip_unchanged_frames" type="checkbox" class="accent-emerald-500" />
      </label>
    </div>

    <div class="flex justify-end pt-2">
      <button
        type="button"
        class="rounded-xl bg-emerald-500 px-4 py-2 text-xs font-medium text-white hover:bg-emerald-600"
        :disabled="saving"
        @click="$emit('save')"
      >
        {{ t('ocr.save') }}
      </button>
    </div>
  </section>
</template>
