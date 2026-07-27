/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  // dev: /api → Solution 서버(:8080). 프로덕션은 리버스 프록시가 담당.
  // 오버라이드: VITE_API_PROXY_TARGET (기본 http://localhost:8080).
  server: {
    proxy: {
      '/api': {
        target: process.env.VITE_API_PROXY_TARGET ?? 'http://localhost:8080',
        changeOrigin: true,
      },
    },
  },
  // 유닛 테스트는 node 환경 단일 프로젝트다. 브라우저가 필요한 UI 검증은
  // Playwright E2E(`npm run e2e`)가 실앱을 상대로 수행한다 — ADR-032(Storybook 은퇴).
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts'],
  },
});
