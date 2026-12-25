<script setup lang="ts">
import { Cpu } from 'lucide-vue-next'
import type { FrameResult, PipelineStatus } from '../types'

defineProps<{
  status: PipelineStatus
  backendLabel: string
  cacheHitRate: string
  latestFrame: FrameResult | null
}>()
</script>

<template>
  <section class="space-y-4">
    <div class="grid grid-cols-1 gap-4 sm:grid-cols-4">
      <div class="rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-zinc-800/80 dark:bg-zinc-900">
        <div class="text-xs text-slate-500 dark:text-zinc-400">运行状态</div>
        <div class="mt-1.5 flex items-center gap-2 text-base font-semibold">
          <span
            class="h-2.5 w-2.5 rounded-full"
            :class="status.running ? 'bg-emerald-500 animate-pulse' : 'bg-slate-300 dark:bg-zinc-600'"
          />
          <span>{{ status.running ? '运行中' : '已停止' }}</span>
        </div>
      </div>
      <div class="rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-zinc-800/80 dark:bg-zinc-900">
        <div class="text-xs text-slate-500 dark:text-zinc-400">推理后端</div>
        <div class="mt-1.5 flex items-center gap-1.5 text-base font-semibold">
          <Cpu class="h-4 w-4 text-emerald-500" />
          <span>{{ backendLabel }}</span>
        </div>
      </div>
      <div class="rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-zinc-800/80 dark:bg-zinc-900">
        <div class="text-xs text-slate-500 dark:text-zinc-400">缓存命中率</div>
        <div class="mt-1.5 text-base font-semibold">{{ cacheHitRate }}</div>
        <div class="text-[11px] text-slate-400 dark:text-zinc-500">{{ status.cache_entries }} 条缓存</div>
      </div>
      <div class="rounded-2xl border border-slate-200/80 bg-white p-4 dark:border-zinc-800/80 dark:bg-zinc-900">
        <div class="text-xs text-slate-500 dark:text-zinc-400">单帧往返</div>
        <div class="mt-1.5 text-base font-semibold">{{ status.timing.roundtrip_ms.toFixed(1) }} ms</div>
        <div class="text-[11px] text-slate-400 dark:text-zinc-500">
          跳过 {{ status.skipped_ticks }} 帧
        </div>
      </div>
    </div>

    <!-- TranslatorX-style Latency Breakdown -->
    <div class="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-zinc-800/80 dark:bg-zinc-900">
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-sm font-semibold">全链路耗时统计（TranslatorX 模型）</h2>
        <span class="rounded-lg bg-slate-100 px-2.5 py-1 text-[11px] font-medium text-slate-600 dark:bg-zinc-800 dark:text-zinc-300">
          分析尺寸 {{ status.timing.analysis_width }} × {{ status.timing.analysis_height }}
        </span>
      </div>
      <div class="grid grid-cols-2 gap-3 text-xs sm:grid-cols-4">
        <div class="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/60">
          <div class="text-slate-500 dark:text-zinc-400">截图耗时</div>
          <div class="mt-1 font-mono text-sm font-semibold">{{ status.timing.capture_ms.toFixed(1) }} ms</div>
          <div class="mt-0.5 text-[10px] text-slate-400 dark:text-zinc-500">
            间隔 {{ status.timing.wait_ms.toFixed(0) }} ms
          </div>
        </div>
        <div class="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/60">
          <div class="text-slate-500 dark:text-zinc-400">OCR 推理</div>
          <div class="mt-1 font-mono text-sm font-semibold">{{ status.timing.ocr_ms.toFixed(1) }} ms</div>
          <div class="mt-0.5 text-[10px] text-slate-400 dark:text-zinc-500">
            预 {{ status.timing.prepare_ms.toFixed(0) }} / 检 {{ status.timing.det_ms.toFixed(0) }} / 识 {{ status.timing.rec_ms.toFixed(0) }}
          </div>
        </div>
        <div class="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/60">
          <div class="text-slate-500 dark:text-zinc-400">清洗与合并</div>
          <div class="mt-1 font-mono text-sm font-semibold">{{ status.timing.clean_ms.toFixed(2) }} ms</div>
          <div class="mt-0.5 text-[10px] text-slate-400 dark:text-zinc-500">
            缓存 {{ status.timing.cache_ms.toFixed(2) }} ms
          </div>
        </div>
        <div class="rounded-xl bg-slate-50 p-3 dark:bg-zinc-950/60">
          <div class="text-slate-500 dark:text-zinc-400">翻译耗时</div>
          <div class="mt-1 font-mono text-sm font-semibold">{{ status.timing.translation_ms.toFixed(1) }} ms</div>
          <div class="mt-0.5 text-[10px] text-slate-400 dark:text-zinc-500">
            总往返 {{ status.timing.roundtrip_ms.toFixed(0) }} ms
          </div>
        </div>
      </div>
    </div>

    <!-- Latest Processed Result Preview -->
    <div class="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-zinc-800/80 dark:bg-zinc-900">
      <h2 class="mb-3 text-sm font-semibold">最新帧识别与合并结果</h2>
      <div v-if="latestFrame?.items?.length" class="space-y-2.5">
        <div
          v-for="(item, idx) in latestFrame.items"
          :key="idx"
          class="rounded-xl border border-slate-200/70 bg-slate-50 p-3 dark:border-zinc-800 dark:bg-zinc-950/60"
        >
          <div class="flex items-center justify-between text-[11px] text-slate-400 dark:text-zinc-500">
            <span>置信度 {{ (item.confidence * 100).toFixed(0) }}%</span>
            <span>框坐标 ({{ Math.round(item.box_points[0].x) }}, {{ Math.round(item.box_points[0].y) }})</span>
          </div>
          <div class="mt-1 text-sm font-medium">{{ item.text }}</div>
          <div class="mt-1 text-xs text-emerald-600 dark:text-emerald-400">{{ item.translation }}</div>
        </div>
      </div>
      <div v-else class="rounded-xl border border-dashed border-slate-200 p-6 text-center text-xs text-slate-400 dark:border-zinc-800 dark:text-zinc-500">
        点击右上角「启动实时翻译」查看实时流水线与合并效果（当前已内置噪声过滤与换行合并逻辑）
      </div>
    </div>
  </section>
</template>
