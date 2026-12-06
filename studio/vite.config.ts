import { resolve } from 'node:path';
import { defineConfig } from 'vite';

export default defineConfig({
  root: resolve(__dirname),
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    rollupOptions: {
      input: {
        studio: resolve(__dirname, 'index.html'),
        twin: resolve(__dirname, 'twin.html'),
      },
    },
  },
  server: {
    port: 5179,
    strictPort: false,
  },
});
