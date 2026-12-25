<script setup lang="ts">
import { FolderOpen, RefreshCw } from 'lucide-vue-next'
import { t } from '../i18n'
import type { AppConfig, DiagnosticsReport } from '../types'

const config = defineModel<AppConfig>('config', { required: true })

defineProps<{
  diagRunning: boolean
  diagError: string
  diagReport: DiagnosticsReport | null
  logTail: string
  logLoading: boolean
}>()

defineEmits<{
  (e: 'save'): void
  (e: 'run-diagnostics'): void
  (e: 'refresh-log'): void
  (e: 'open-log-dir'): void
}>()
</script>

<template>
  <section class="space-y-4">
    <div class="rounded-2xl border border-slate-200/80 bg-white p-5 space-y-4 dark:border-zinc-800/80 dark:bg-zinc-900">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 class="text-sm font-semibold">{{ t('dbg.title') }}</h2>
          <p class="mt-0.5 text-xs text-slate-500 dark:text-zinc-400">
            {{ t('dbg.desc') }}
          </p>
        </div>
        <label class="flex items-center gap-2 text-xs">
          <input
            v-model="config.debug_logging"
            type="checkbox"
            class="accent-emerald-500"
            @change="$emit('save')"
          />
          <span>{{ t('dbg.toggle') }}</span>
        </label>
      </div>

      <div class="flex flex-wrap gap-2">
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-xl bg-emerald-500 px-3.5 py-2 text-xs font-medium text-white hover:bg-emerald-600 disabled:opacity-60"
          :disabled="diagRunning"
          @click="$emit('run-diagnostics')"
        >
          <RefreshCw class="h-3.5 w-3.5" :class="diagRunning ? 'animate-spin' : ''" />
          <span>{{ diagRunning ? t('dbg.runningDiag') : t('dbg.runDiag') }}</span>
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 px-3.5 py-2 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
          @click="$emit('refresh-log')"
        >
          <RefreshCw class="h-3.5 w-3.5" />
          <span>{{ t('dbg.refreshLog') }}</span>
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 px-3.5 py-2 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
          @click="$emit('open-log-dir')"
        >
          <FolderOpen class="h-3.5 w-3.5" />
          <span>{{ t('dbg.openDir') }}</span>
        </button>
      </div>

      <div v-if="diagError" class="rounded-xl border border-rose-300/70 bg-rose-50 p-3 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/40 dark:text-rose-300">
        {{ diagError }}
      </div>

      <div v-if="diagReport" class="space-y-2">
        <div
          class="rounded-xl px-3 py-2 text-xs font-semibold"
          :class="diagReport.ok ? 'bg-emerald-500/10 text-emerald-600 dark:text-emerald-400' : 'bg-rose-500/10 text-rose-600 dark:text-rose-400'"
        >
          {{ diagReport.ok ? t('dbg.diagAllOk') : t('dbg.diagFail') }}
        </div>
        <div
          v-for="item in diagReport.items"
          :key="item.name"
          class="rounded-xl border p-3 text-xs"
          :class="
            item.ok
              ? 'border-slate-200/70 bg-slate-50 dark:border-zinc-800 dark:bg-zinc-950/60'
              : 'border-rose-300/80 bg-rose-50 dark:border-rose-900/70 dark:bg-rose-950/40'
          "
        >
          <div class="flex items-center gap-2 font-medium">
            <span
              class="h-2 w-2 rounded-full"
              :class="item.ok ? 'bg-emerald-500' : 'bg-rose-500'"
            />
            <span>{{ item.name }}</span>
          </div>
          <div class="mt-1 break-all font-mono text-[11px] text-slate-600 dark:text-zinc-400">
            {{ item.detail }}
          </div>
        </div>
      </div>
    </div>

    <div class="rounded-2xl border border-slate-200/80 bg-white p-5 dark:border-zinc-800/80 dark:bg-zinc-900">
      <div class="mb-2 flex items-center justify-between">
        <h2 class="text-sm font-semibold">{{ t('dbg.logTitle') }}</h2>
        <span class="text-[11px] text-slate-400">{{ logLoading ? t('dbg.logLoading') : '' }}</span>
      </div>
      <pre
        class="max-h-96 overflow-auto rounded-xl bg-slate-950 p-3 font-mono text-[11px] leading-relaxed text-slate-200"
      >{{ logTail || t('dbg.logEmpty') }}</pre>
    </div>
  </section>
</template>
