<script setup lang="ts">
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
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">OCR 推理后端</span>
        <select
          v-model="config.ocr_backend"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        >
          <option value="openvino_cpu">OpenVINO CPU（推荐，切换需重启）</option>
          <option value="onnx_cpu">ONNX Runtime CPU（切换需重启）</option>
        </select>
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">分析长边缩放上限 (px)</span>
        <input
          v-model.number="config.ocr_max_side"
          type="number"
          min="640"
          max="2560"
          step="64"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">置信度阈值</span>
        <input
          v-model.number="config.confidence_threshold"
          type="number"
          min="0.1"
          max="0.95"
          step="0.05"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">识别 Batch Size</span>
        <input
          v-model.number="config.rec_batch_num"
          type="number"
          min="1"
          max="64"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">采集后端</span>
        <select
          v-model="config.capture_backend"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        >
          <option value="auto">自动选择（Win11 WGC / Win10 GDI）</option>
          <option value="wgc">WGC 无边框（仅 Win11）</option>
          <option value="gdi">GDI BitBlt（主屏，兼容性最佳）</option>
          <option value="wgc_border">WGC 带边框（Win10 单窗口）</option>
        </select>
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">目标窗口</span>
        <input
          v-model="config.target_window"
          placeholder="自动匹配当前前台窗口"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
    </div>

    <div class="grid grid-cols-1 gap-3 pt-2 sm:grid-cols-3">
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>启用噪声过滤</span>
        <input v-model="config.filter_noise" type="checkbox" class="accent-emerald-500" />
      </label>
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>智能合并换行句子</span>
        <input v-model="config.merge_wrapped_lines" type="checkbox" class="accent-emerald-500" />
      </label>
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>跳过静止画面（省 CPU）</span>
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
        保存 OCR 设置
      </button>
    </div>
  </section>
</template>
