import { createApp } from 'vue'
import './style.css'
import App from './App.vue'
import Overlay from './Overlay.vue'

const isOverlay = location.hash === '#overlay'
if (isOverlay) {
  document.documentElement.style.background = 'transparent'
  document.body.style.background = 'transparent'
  document.body.className = ''
}
createApp(isOverlay ? Overlay : App).mount('#app')
