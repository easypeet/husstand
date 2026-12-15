import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Filene bygges rett inn i husk/dist, som Rust-programmet tar med i binærfilen.
export default defineConfig({
  base: './',
  plugins: [svelte()],
  build: {
    outDir: '../husk/dist',
    emptyOutDir: false,
    cssCodeSplit: false,
    modulePreload: false,
    target: 'es2020',
    rollupOptions: {
      input: 'src/main.js',
      output: { entryFileNames: 'app.js', assetFileNames: 'app[extname]', inlineDynamicImports: true },
    },
  },
  server: { proxy: { '/api': 'http://127.0.0.1:8099' } },
});
