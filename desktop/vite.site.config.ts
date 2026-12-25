import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

/** The download page. Cloudflare builds it with `pnpm build:site` on every push to main. */
export default defineConfig({
  root: 'site',
  plugins: [react(), tailwindcss()],
  build: { outDir: '../dist-site', emptyOutDir: true },
  server: { port: 1430, strictPort: true, fs: { allow: ['..'] } },
});
