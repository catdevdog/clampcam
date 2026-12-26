import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [svelte()],
  // Windows 11의 WebView2는 늘 최신 Chromium.
  build: { target: 'esnext', assetsInlineLimit: 0 },
});
