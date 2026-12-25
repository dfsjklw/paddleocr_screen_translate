import { createApp } from 'vue'
import './style.css'
import App from './App.vue'
import Overlay from './Overlay.vue'
import RegionSelector from './RegionSelector.vue'

const hash = location.hash
if (hash === '#overlay' || hash === '#region-selector') {
  document.documentElement.style.background = 'transparent'
  document.body.style.background = 'transparent'
  document.body.className = ''
}

const root =
  hash === '#overlay' ? Overlay : hash === '#region-selector' ? RegionSelector : App
createApp(root).mount('#app')
