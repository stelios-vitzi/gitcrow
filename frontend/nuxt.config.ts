export default defineNuxtConfig({
  ssr: false,
  telemetry: false,
  devtools: { enabled: false },
  css: ['~/assets/main.css'],
  app: { head: { title: 'VijiGit', htmlAttrs: { lang: 'en' } } },
  vite: { clearScreen: false, envPrefix: ['VITE_', 'TAURI_ENV_'] },
  typescript: { strict: true },
  compatibilityDate: '2026-10-21',
})
