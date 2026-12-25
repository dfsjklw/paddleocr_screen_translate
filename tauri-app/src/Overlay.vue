<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { AppConfig, FrameResult } from './types'

const frame = ref<FrameResult | null>(null)
const dpr = ref(window.devicePixelRatio || 1)
const viewportWidth = ref(window.innerWidth)
const cfg = ref<Pick<AppConfig, 'overlay_opacity' | 'overlay_font_size' | 'show_latency_hud'>>({
  overlay_opacity: 0.85,
  overlay_font_size: 16,
  show_latency_hud: true,
})
const unlisteners: UnlistenFn[] = []

const visibleItems = computed(() =>
  (frame.value?.items ?? []).filter((it) => Boolean(it.translation)),
)

function onResize() {
  dpr.value = window.devicePixelRatio || 1
  viewportWidth.value = window.innerWidth
}

function style(item: FrameResult['items'][number]) {
  const scale = dpr.value || 1
  const xs = item.box_points.map((p) => p.x)
  const ys = item.box_points.map((p) => p.y)
  const left = Math.min(...xs) / scale
  const top = Math.min(...ys) / scale
  const width = (Math.max(...xs) - Math.min(...xs)) / scale
  const height = (Math.max(...ys) - Math.min(...ys)) / scale
  const maxWidth = Math.max(80, Math.min(Math.max(width * 1.6, 260), viewportWidth.value - left - 8))
  return {
    left: `${left}px`,
    top: `${top}px`,
    minWidth: `${width}px`,
    maxWidth: `${maxWidth}px`,
    minHeight: `${height}px`,
    fontSize: `${cfg.value.overlay_font_size}px`,
    background: `rgba(0,0,0,${cfg.value.overlay_opacity})`,
  }
}

onMounted(async () => {
  window.addEventListener('resize', onResize)
  let gotLiveFrame = false
  let gotLiveConfig = false
  // Subscribe before fetching initial snapshot so no event in between is dropped.
  try {
    unlisteners.push(
      await listen<FrameResult | null>('st:frame', (event) => {
        gotLiveFrame = true
        frame.value = event.payload
      }),
    )
    unlisteners.push(
      await listen<AppConfig>('st:config', (event) => {
        gotLiveConfig = true
        cfg.value = event.payload
      }),
    )
  } catch {
    /* ignore outside Tauri runtime */
  }
  try {
    const [initialFrame, initialCfg] = await Promise.all([
      invoke<FrameResult | null>('get_latest_frame'),
      invoke<AppConfig>('get_config'),
    ])
    if (!gotLiveFrame) {
      frame.value = initialFrame
    }
    if (!gotLiveConfig) {
      cfg.value = initialCfg
    }
  } catch {
    /* ignore */
  }
})

onUnmounted(() => {
  window.removeEventListener('resize', onResize)
  for (const unlisten of unlisteners) {
    unlisten()
  }
  unlisteners.length = 0
})
</script>

<template>
  <div class="fixed inset-0 overflow-hidden" style="background: transparent">
    <div
      v-for="(item, i) in visibleItems"
      :key="`${i}-${item.text}`"
      class="absolute break-words rounded px-1.5 py-0.5 leading-snug text-white"
      :style="style(item)"
    >
      {{ item.translation }}
    </div>
    <div
      v-if="cfg.show_latency_hud && frame"
      class="absolute right-2 top-2 rounded bg-black/60 px-2 py-1 font-mono text-[11px] text-emerald-300"
    >
      ocr {{ frame.timing.ocr_ms.toFixed(0) }}ms · tr {{ frame.timing.translation_ms.toFixed(0) }}ms ·
      {{ frame.timing.roundtrip_ms.toFixed(0) }}ms
    </div>
  </div>
</template>
