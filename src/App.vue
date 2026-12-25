<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import {
  Activity,
  Bug,
  Globe,
  Languages,
  Layers,
  Moon,
  Play,
  ScanText,
  Square,
  Sun,
} from 'lucide-vue-next'
import DebugTab from './components/DebugTab.vue'
import OcrTab from './components/OcrTab.vue'
import OverlayTab from './components/OverlayTab.vue'
import OverviewTab from './components/OverviewTab.vue'
import TranslateTab from './components/TranslateTab.vue'
import { setLocale, t } from './i18n'
import type { AppConfig, CameraDevice, DiagnosticsReport, FrameResult, PipelineStatus } from './types'

type NavTab = 'overview' | 'ocr' | 'translate' | 'overlay' | 'debug'

const activeTab = ref<NavTab>('overview')
const isDark = ref(true)
const saving = ref(false)
const saveMessage = ref('')

const config = ref<AppConfig>({
  capture_backend: 'auto',
  target_window: '自动匹配当前前台窗口',
  capture_region: null,
  camera_device_index: 0,
  ui_language: 'zh',
  ocr_backend: 'openvino_cpu',
  ocr_max_side: 1280,
  confidence_threshold: 0.4,
  rec_batch_num: 16,
  enable_angle_cls: false,
  merge_wrapped_lines: true,
  filter_noise: true,
  translator_engine: 'openai_compatible',
  source_language: 'en',
  target_language: 'zh-CN',
  api_endpoint: 'http://192.168.31.144:8080/v1',
  api_key: '',
  model_name: 'nllb-600m-en-zh',
  interval_ms: 250,
  single_in_flight: true,
  skip_unchanged_frames: true,
  translation_concurrency: 8,
  translation_retries: 2,
  translation_timeout_ms: 20000,
  enable_cache: true,
  overlay_enabled: true,
  overlay_opacity: 0.85,
  overlay_font_size: 16,
  show_latency_hud: true,
  debug_logging: false,
  hotkey_toggle: 'F8',
  hotkey_select_region: 'Ctrl+Shift+S',
  theme: 'dark',
})

const status = ref<PipelineStatus>({
  running: false,
  cache_entries: 0,
  cache_hits: 0,
  cache_misses: 0,
  total_frames: 0,
  skipped_ticks: 0,
  active_backend: 'openvino_cpu',
  last_error: null,
  timing: {
    wait_ms: 250,
    capture_ms: 0,
    dispatch_ms: 0,
    ocr_ms: 0,
    prepare_ms: 0,
    det_ms: 0,
    rec_ms: 0,
    clean_ms: 0,
    cache_ms: 0,
    translation_ms: 0,
    render_ms: 0,
    roundtrip_ms: 0,
    skipped_ticks: 0,
    analysis_width: 1280,
    analysis_height: 720,
  },
})

const latestFrame = ref<FrameResult | null>(null)
const cameraDevices = ref<CameraDevice[]>([])
const diagReport = ref<DiagnosticsReport | null>(null)
const diagRunning = ref(false)
const diagError = ref('')
const logTail = ref('')
const logLoading = ref(false)
const testRunning = ref(false)
const testResult = ref('')
const testError = ref('')
const unlisteners: UnlistenFn[] = []
let saveMsgTimer: number | undefined

const navItems = computed(() => [
  { id: 'overview' as const, label: t('nav.overview'), icon: Activity },
  { id: 'ocr' as const, label: t('nav.ocr'), icon: ScanText },
  { id: 'translate' as const, label: t('nav.translate'), icon: Languages },
  { id: 'overlay' as const, label: t('nav.overlay'), icon: Layers },
  { id: 'debug' as const, label: t('nav.debug'), icon: Bug },
])

const cacheHitRate = computed(() => {
  const total = status.value.cache_hits + status.value.cache_misses
  if (!total) return '0%'
  return `${((status.value.cache_hits / total) * 100).toFixed(0)}%`
})

const backendLabel = computed(() => {
  const map: Record<string, string> = {
    openvino_cpu: 'OpenVINO CPU',
    onnx_directml: 'DirectML GPU',
    onnx_cpu: 'ONNX CPU',
  }
  return map[config.value.ocr_backend] ?? config.value.ocr_backend
})

function applyTheme(dark: boolean) {
  isDark.value = dark
  document.documentElement.classList.toggle('dark', dark)
}

function toggleTheme() {
  const next = !isDark.value
  applyTheme(next)
  config.value.theme = next ? 'dark' : 'light'
  saveConfig()
}

function toggleLanguage() {
  const next = config.value.ui_language === 'en' ? 'zh' : 'en'
  config.value.ui_language = next
  setLocale(next)
  saveConfig()
}

async function saveConfig(): Promise<boolean> {
  saving.value = true
  saveMessage.value = ''
  if (saveMsgTimer !== undefined) {
    window.clearTimeout(saveMsgTimer)
    saveMsgTimer = undefined
  }
  try {
    const saved = await invoke<AppConfig>('save_config', { config: config.value })
    config.value = saved
    setLocale(saved.ui_language)
    saveMessage.value = t('header.saved')
    saveMsgTimer = window.setTimeout(() => {
      saveMessage.value = ''
      saveMsgTimer = undefined
    }, 1500)
    return true
  } catch (err) {
    saveMessage.value = `${t('header.saveFailed')}: ${String(err)}`
    return false
  } finally {
    saving.value = false
  }
}

async function toggleRun() {
  try {
    if (status.value.running) {
      status.value = await invoke<PipelineStatus>('stop_translation')
    } else {
      const ok = await saveConfig()
      if (!ok) return
      status.value = await invoke<PipelineStatus>('start_translation')
    }
  } catch (err) {
    status.value.last_error = String(err)
  }
}

async function clearCache() {
  try {
    status.value = await invoke<PipelineStatus>('clear_cache')
  } catch (err) {
    status.value.last_error = String(err)
  }
}

async function refreshCameras() {
  try {
    cameraDevices.value = await invoke<CameraDevice[]>('list_camera_devices')
  } catch {
    cameraDevices.value = []
  }
}

async function openRegionSelector() {
  try {
    await invoke('open_region_selector')
  } catch (err) {
    status.value.last_error = String(err)
  }
}

async function clearRegion() {
  try {
    const saved = await invoke<AppConfig>('set_capture_region', { region: null })
    config.value = saved
  } catch (err) {
    status.value.last_error = String(err)
  }
}

async function runDiagnostics() {
  diagRunning.value = true
  diagError.value = ''
  try {
    diagReport.value = await invoke<DiagnosticsReport>('run_diagnostics')
  } catch (err) {
    diagError.value = String(err)
  } finally {
    diagRunning.value = false
  }
  await refreshLog()
}

async function refreshLog() {
  logLoading.value = true
  try {
    logTail.value = await invoke<string>('get_log_tail', { lines: 300 })
  } catch (err) {
    logTail.value = `${String(err)}`
  } finally {
    logLoading.value = false
  }
}

async function openLogDir() {
  try {
    await invoke<string>('open_log_dir')
  } catch (err) {
    diagError.value = String(err)
  }
}

async function testTranslator() {
  testRunning.value = true
  testResult.value = ''
  testError.value = ''
  try {
    testResult.value = await invoke<string>('test_translator', {
      endpoint: config.value.api_endpoint,
      apiKey: config.value.api_key,
      sourceLang: config.value.source_language,
      targetLang: config.value.target_language,
      text: 'Hello world, this is a real-time translation test.',
      model: config.value.model_name,
    })
  } catch (err) {
    testError.value = String(err)
  } finally {
    testRunning.value = false
  }
}

watch(activeTab, (tab) => {
  if (tab === 'debug') {
    refreshLog()
  } else if (tab === 'ocr' && config.value.capture_backend === 'directshow') {
    refreshCameras()
  }
})

onMounted(async () => {
  let gotLiveStatus = false
  let gotLiveFrame = false
  let gotLiveConfig = false
  try {
    unlisteners.push(
      await listen<PipelineStatus>('st:status', (event) => {
        gotLiveStatus = true
        status.value = event.payload
      }),
    )
    unlisteners.push(
      await listen<FrameResult | null>('st:frame', (event) => {
        gotLiveFrame = true
        latestFrame.value = event.payload
      }),
    )
    unlisteners.push(
      await listen<AppConfig>('st:config', (event) => {
        gotLiveConfig = true
        config.value = event.payload
        applyTheme(event.payload.theme !== 'light')
        setLocale(event.payload.ui_language)
      }),
    )
  } catch {
    // Allow frontend preview in browser mode without Tauri runtime
  }
  try {
    const [loaded, st, frame] = await Promise.all([
      invoke<AppConfig>('get_config'),
      invoke<PipelineStatus>('get_status'),
      invoke<FrameResult | null>('get_latest_frame'),
    ])
    if (!gotLiveConfig) {
      config.value = loaded
      applyTheme(loaded.theme !== 'light')
      setLocale(loaded.ui_language)
    }
    if (!gotLiveStatus) {
      status.value = st
    }
    if (!gotLiveFrame) {
      latestFrame.value = frame
    }
  } catch {
    if (!gotLiveConfig) {
      applyTheme(true)
    }
  }
})

onUnmounted(() => {
  if (saveMsgTimer !== undefined) {
    window.clearTimeout(saveMsgTimer)
    saveMsgTimer = undefined
  }
  for (const unlisten of unlisteners) {
    unlisten()
  }
  unlisteners.length = 0
})
</script>

<template>
  <div class="flex h-screen overflow-hidden bg-slate-50 text-slate-900 dark:bg-zinc-950 dark:text-zinc-100">
    <!-- MicYou-style Sidebar -->
    <aside class="flex w-60 shrink-0 flex-col border-r border-slate-200/80 bg-white/80 p-4 backdrop-blur dark:border-zinc-800/80 dark:bg-zinc-900/70">
      <div class="mb-6 flex items-center gap-3 px-2">
        <div class="flex h-9 w-9 items-center justify-center rounded-xl bg-emerald-500 text-white shadow-sm shadow-emerald-500/30">
          <ScanText class="h-5 w-5" />
        </div>
        <div>
          <div class="text-sm font-semibold tracking-tight">ScreenTranslate</div>
          <div class="text-[11px] text-slate-500 dark:text-zinc-400">Rust · Tauri 2 · Vue 3</div>
        </div>
      </div>

      <nav class="flex-1 space-y-1">
        <button
          v-for="item in navItems"
          :key="item.id"
          type="button"
          class="flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition-colors"
          :class="
            activeTab === item.id
              ? 'bg-emerald-500/12 text-emerald-600 dark:bg-emerald-500/15 dark:text-emerald-400'
              : 'text-slate-600 hover:bg-slate-100 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-200'
          "
          @click="activeTab = item.id"
        >
          <component :is="item.icon" class="h-4 w-4" />
          <span>{{ item.label }}</span>
        </button>
      </nav>

      <div class="mt-4 space-y-1.5 border-t border-slate-200/80 pt-4 dark:border-zinc-800/80">
        <button
          type="button"
          class="flex w-full items-center justify-between rounded-xl px-3 py-2 text-xs font-medium text-slate-600 transition hover:bg-slate-100 dark:text-zinc-400 dark:hover:bg-zinc-800/70"
          @click="toggleLanguage"
        >
          <span>{{ t('sidebar.lang') }}</span>
          <Globe class="h-4 w-4" />
        </button>
        <button
          type="button"
          class="flex w-full items-center justify-between rounded-xl px-3 py-2 text-xs font-medium text-slate-600 transition hover:bg-slate-100 dark:text-zinc-400 dark:hover:bg-zinc-800/70"
          @click="toggleTheme"
        >
          <span>{{ isDark ? t('sidebar.dark') : t('sidebar.light') }}</span>
          <Moon v-if="isDark" class="h-4 w-4" />
          <Sun v-else class="h-4 w-4" />
        </button>
        <div class="px-3 pt-1 text-[11px] text-slate-400 dark:text-zinc-500">
          {{ t('sidebar.credit') }}
        </div>
      </div>
    </aside>

    <!-- Main Content -->
    <main class="flex-1 overflow-y-auto p-6">
      <div class="mx-auto max-w-4xl space-y-5">
        <header class="flex items-center justify-between">
          <div>
            <h1 class="text-xl font-semibold tracking-tight">
              {{ navItems.find((n) => n.id === activeTab)?.label }}
            </h1>
            <p class="mt-0.5 text-xs text-slate-500 dark:text-zinc-400">
              {{ t('header.subtitle') }}
            </p>
          </div>
          <div class="flex items-center gap-3">
            <span v-if="saveMessage" class="text-xs font-medium text-emerald-600 dark:text-emerald-400">
              {{ saveMessage }}
            </span>
            <button
              type="button"
              class="inline-flex items-center gap-2 rounded-xl px-4 py-2 text-sm font-medium text-white shadow-sm transition active:scale-[0.98]"
              :class="
                status.running
                  ? 'bg-rose-500 hover:bg-rose-600 shadow-rose-500/25'
                  : 'bg-emerald-500 hover:bg-emerald-600 shadow-emerald-500/25'
              "
              @click="toggleRun"
            >
              <Square v-if="status.running" class="h-4 w-4 fill-current" />
              <Play v-else class="h-4 w-4 fill-current" />
              <span>{{ status.running ? t('header.stop') : t('header.start') }}</span>
            </button>
          </div>
        </header>

        <div
          v-if="status.last_error"
          class="flex items-start gap-3 rounded-2xl border border-rose-300/80 bg-rose-50 px-4 py-3 text-xs text-rose-700 dark:border-rose-900/70 dark:bg-rose-950/40 dark:text-rose-300"
        >
          <Bug class="mt-0.5 h-4 w-4 shrink-0" />
          <div class="flex-1 break-all">
            <div class="font-semibold">{{ t('error.title') }}</div>
            <div class="mt-0.5 font-mono">{{ status.last_error }}</div>
            <button type="button" class="mt-1 underline" @click="activeTab = 'debug'">
              {{ t('error.openDebug') }}
            </button>
          </div>
        </div>

        <OverviewTab
          v-if="activeTab === 'overview'"
          :status="status"
          :backend-label="backendLabel"
          :cache-hit-rate="cacheHitRate"
          :latest-frame="latestFrame"
        />
        <OcrTab
          v-else-if="activeTab === 'ocr'"
          v-model:config="config"
          :saving="saving"
          :camera-devices="cameraDevices"
          @save="saveConfig"
          @refresh-cameras="refreshCameras"
          @select-region="openRegionSelector"
          @clear-region="clearRegion"
        />
        <TranslateTab
          v-else-if="activeTab === 'translate'"
          v-model:config="config"
          :status="status"
          :saving="saving"
          :test-running="testRunning"
          :test-result="testResult"
          :test-error="testError"
          @save="saveConfig"
          @clear-cache="clearCache"
          @test-translator="testTranslator"
        />
        <OverlayTab
          v-else-if="activeTab === 'overlay'"
          v-model:config="config"
          :saving="saving"
          @save="saveConfig"
        />
        <DebugTab
          v-else-if="activeTab === 'debug'"
          v-model:config="config"
          :diag-running="diagRunning"
          :diag-error="diagError"
          :diag-report="diagReport"
          :log-tail="logTail"
          :log-loading="logLoading"
          @save="saveConfig"
          @run-diagnostics="runDiagnostics"
          @refresh-log="refreshLog"
          @open-log-dir="openLogDir"
        />
      </div>
    </main>
  </div>
</template>
