import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'path';
import { TanStackRouterVite } from '@tanstack/router-plugin/vite';

const src = (file: string) => path.resolve(import.meta.dirname, './src', file);

// https://vite.dev/config/
export default defineConfig({
  plugins: [TanStackRouterVite({ autoCodeSplitting: true }), react()],
  resolve: {
    alias: {
      '@': src(''),
    },
  },
  build: {
    // The API's security policy blocks fonts inlined as data: URLs.
    assetsInlineLimit: (file) => (file.endsWith('.woff2') ? false : undefined),
  },
  server: {
    proxy: {
      '/api': {
        target: process.env.API_PROXY_TARGET || 'http://localhost:3000',
        // The API refuses a sign-in when the host is not the one that the browser shows.
        changeOrigin: false,
      },
    },
  },
});
