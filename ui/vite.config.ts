import { defineConfig } from 'vite';
import { readFileSync } from 'node:fs';
import { svelte } from '@sveltejs/vite-plugin-svelte';

const pkg = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8')) as {
  version: string;
};

/** Address the Laniakea service prefers (see laniakea-service PREFERRED_PORT). */
const SERVICE = 'http://127.0.0.1:47820';

// Dev server listens on loopback only: the UI must never be exposed
// on the network by accident (GDD 7.5, network server is off by default).
export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    // Desktop dev mode (`npm run desktop`): the window loads this server for
    // hot reload, and API calls go through to the real service. The service
    // only accepts its own Host and Origin, so both are rewritten here.
    proxy:
      mode === 'desktop'
        ? Object.fromEntries(
            ['/api', '/launch'].map((path) => [
              path,
              {
                target: SERVICE,
                changeOrigin: true,
                configure: (proxy) =>
                  proxy.on('proxyReq', (request) => {
                    if (request.getHeader('origin')) request.setHeader('origin', SERVICE);
                  }),
              },
            ]),
          )
        : undefined,
  },
}));
