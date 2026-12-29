/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import pkg from './package.json' with { type: 'json' };
import { gzipBuild } from './scripts/gzipBuild';
import { laterFilesInPage } from './scripts/laterFiles';

export default defineConfig({
  plugins: [react(), laterFilesInPage(), gzipBuild()],
  // Status bar version label; package.json is its only source.
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  // Dev only: /api goes to the Solution server; in production a reverse proxy does this.
  // Override with VITE_API_PROXY_TARGET (default http://localhost:8080).
  server: {
    proxy: {
      '/api': {
        target: process.env.VITE_API_PROXY_TARGET ?? 'http://localhost:8080',
        changeOrigin: true,
      },
    },
  },
  // Unit tests run in a single node-environment project. UI checks that need a browser are
  // Playwright E2E (`npm run e2e`) against the real app. See ADR-032.
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts', 'scripts/**/*.test.ts'],
    setupFiles: ['scripts/vitestWasm.ts', 'src/locales/testSetup.ts'],
  },
});
