<script setup lang="ts">
import { RefreshCw, Trash2 } from 'lucide-vue-next'
import { t } from '../i18n'
import type { AppConfig, PipelineStatus } from '../types'

const config = defineModel<AppConfig>('config', { required: true })

defineProps<{
  status: PipelineStatus
  saving: boolean
  testRunning: boolean
  testResult: string
  testError: string
}>()

defineEmits<{
  (e: 'save'): void
  (e: 'clear-cache'): void
  (e: 'test-translator'): void
}>()
</script>

<template>
  <section class="rounded-2xl border border-slate-200/80 bg-white p-5 space-y-4 dark:border-zinc-800/80 dark:bg-zinc-900">
    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.engine') }}</span>
        <select
          v-model="config.translator_engine"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        >
          <option value="openai_compatible">OpenAI / Q8B NLLB</option>
          <option value="ollama">Ollama (OpenAI-compatible)</option>
        </select>
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.interval') }}</span>
        <input
          v-model.number="config.interval_ms"
          type="number"
          min="50"
          max="3000"
          step="50"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.sourceLang') }}</span>
        <input
          v-model="config.source_language"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.targetLang') }}</span>
        <input
          v-model="config.target_language"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.concurrency') }}</span>
        <input
          v-model.number="config.translation_concurrency"
          type="number"
          min="1"
          max="32"
          step="1"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.retries') }}</span>
        <input
          v-model.number="config.translation_retries"
          type="number"
          min="0"
          max="5"
          step="1"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.timeout') }}</span>
        <input
          v-model.number="config.translation_timeout_ms"
          type="number"
          min="1000"
          max="120000"
          step="1000"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.model') }}</span>
        <input
          v-model="config.model_name"
          placeholder="nllb-600m-en-zh"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 font-mono text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5 sm:col-span-2">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.endpoint') }}</span>
        <input
          v-model="config.api_endpoint"
          placeholder="http://192.168.31.144:8080/v1"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 font-mono text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
      <label class="block space-y-1.5 sm:col-span-2">
        <span class="text-xs font-medium text-slate-600 dark:text-zinc-300">{{ t('tr.apiKey') }}</span>
        <input
          v-model="config.api_key"
          type="password"
          placeholder="sk-local"
          class="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm outline-none focus:border-emerald-500 dark:border-zinc-700 dark:bg-zinc-950"
        />
      </label>
    </div>

    <div class="grid grid-cols-1 gap-3 pt-1 sm:grid-cols-2">
      <label class="flex items-center justify-between rounded-xl border border-slate-200/80 px-3.5 py-2.5 text-xs dark:border-zinc-800">
        <span>{{ t('tr.enableCache') }}</span>
        <input v-model="config.enable_cache" type="checkbox" class="accent-emerald-500" />
      </label>
    </div>

    <div v-if="testResult" class="rounded-xl border border-emerald-300/70 bg-emerald-50 px-3 py-2 text-xs text-emerald-700 dark:border-emerald-900/60 dark:bg-emerald-950/40 dark:text-emerald-300">
      {{ t('tr.testOk') }}{{ testResult }}
    </div>
    <div v-if="testError" class="rounded-xl border border-rose-300/70 bg-rose-50 px-3 py-2 text-xs text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/40 dark:text-rose-300 break-all">
      {{ t('tr.testFail') }}{{ testError }}
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 pt-2">
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 px-3.5 py-2 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800"
          @click="$emit('clear-cache')"
        >
          <Trash2 class="h-3.5 w-3.5" />
          <span>{{ t('tr.clearCache') }} ({{ status.cache_entries }})</span>
        </button>
        <button
          type="button"
          class="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 px-3.5 py-2 text-xs font-medium text-slate-600 hover:bg-slate-100 dark:border-zinc-700 dark:text-zinc-300 dark:hover:bg-zinc-800 disabled:opacity-60"
          :disabled="testRunning"
          @click="$emit('test-translator')"
        >
          <RefreshCw class="h-3.5 w-3.5" :class="testRunning ? 'animate-spin' : ''" />
          <span>{{ testRunning ? t('tr.testing') : t('tr.test') }}</span>
        </button>
      </div>
      <button
        type="button"
        class="rounded-xl bg-emerald-500 px-4 py-2 text-xs font-medium text-white hover:bg-emerald-600"
        :disabled="saving"
        @click="$emit('save')"
      >
        {{ t('tr.save') }}
      </button>
    </div>
  </section>
</template>
