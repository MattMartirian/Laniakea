import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Dev server listens on loopback only: the UI must never be exposed
// on the network by accident (GDD 7.5, network server is off by default).
export default defineConfig({
  plugins: [svelte()],
  server: { host: '127.0.0.1', port: 5173, strictPort: true },
});
