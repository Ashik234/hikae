// Dev server for the demo harness only: serves the repo root (so /src/main.tsx is the real app)
// plus the pages in scripts/demo/. Not used by `npm run dev` or the Tauri build.
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

const root = fileURLToPath(new URL('../..', import.meta.url));

export default defineConfig({
  root,
  plugins: [react()],
  clearScreen: false,
  logLevel: 'warn',
  server: {
    port: 1437,
    strictPort: false,
    host: '127.0.0.1',
    hmr: false,
    watch: { ignored: ['**/src-tauri/**', '**/scripts/demo/.out/**', '**/docs/**'] },
  },
});
