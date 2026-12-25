<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { t } from './i18n'

const dragging = ref(false)
const startX = ref(0)
const startY = ref(0)
const curX = ref(0)
const curY = ref(0)

const rect = computed(() => {
  const x = Math.min(startX.value, curX.value)
  const y = Math.min(startY.value, curY.value)
  const w = Math.abs(curX.value - startX.value)
  const h = Math.abs(curY.value - startY.value)
  return { x, y, w, h }
})

const physicalSizeText = computed(() => {
  const dpr = window.devicePixelRatio || 1
  return `${Math.round(rect.value.w * dpr)} × ${Math.round(rect.value.h * dpr)}`
})

function onMouseDown(e: MouseEvent) {
  if (e.button !== 0) {
    cancel()
    return
  }
  dragging.value = true
  startX.value = e.clientX
  startY.value = e.clientY
  curX.value = e.clientX
  curY.value = e.clientY
}

function onMouseMove(e: MouseEvent) {
  if (!dragging.value) return
  curX.value = e.clientX
  curY.value = e.clientY
}

async function onMouseUp() {
  if (!dragging.value) return
  dragging.value = false
  const { x, y, w, h } = rect.value
  const dpr = window.devicePixelRatio || 1
  if (w >= 20 && h >= 20) {
    try {
      await invoke('set_capture_region', {
        region: {
          x: Math.round(window.screenX * dpr + x * dpr),
          y: Math.round(window.screenY * dpr + y * dpr),
          width: Math.round(w * dpr),
          height: Math.round(h * dpr),
        },
      })
    } catch {
      await cancel()
    }
  } else {
    await cancel()
  }
}

async function cancel() {
  dragging.value = false
  try {
    await invoke('close_region_selector')
  } catch {
    /* ignore */
  }
}

function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    cancel()
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeyDown)
})
onUnmounted(() => {
  window.removeEventListener('keydown', onKeyDown)
})
</script>

<template>
  <div
    class="fixed inset-0 cursor-crosshair select-none overflow-hidden"
    style="background: rgba(0, 0, 0, 0.42)"
    @mousedown="onMouseDown"
    @mousemove="onMouseMove"
    @mouseup="onMouseUp"
    @contextmenu.prevent="cancel"
  >
    <div
      class="pointer-events-none fixed left-1/2 top-4 -translate-x-1/2 rounded-full bg-black/75 px-4 py-1.5 text-xs font-medium text-white shadow"
    >
      {{ t('region.hint') }}
    </div>

    <div
      v-if="dragging && rect.w > 2 && rect.h > 2"
      class="pointer-events-none fixed border-2 border-emerald-400 bg-emerald-400/10"
      :style="{
        left: `${rect.x}px`,
        top: `${rect.y}px`,
        width: `${rect.w}px`,
        height: `${rect.h}px`,
      }"
    >
      <div
        class="absolute -top-6 left-0 rounded bg-emerald-500 px-1.5 py-0.5 font-mono text-[11px] font-medium text-white"
      >
        {{ physicalSizeText }}
      </div>
    </div>
  </div>
</template>
