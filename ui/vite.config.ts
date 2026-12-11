import { defineConfig } from 'vite';
export default defineConfig({
  base: './',
  server: { fs: { allow: ['..'] } }, // dev mock imports the shared fixture from src-tauri/tests
  build: { rollupOptions: { input: { main: 'index.html', card: 'card.html', settings: 'settings.html' } } },
});
