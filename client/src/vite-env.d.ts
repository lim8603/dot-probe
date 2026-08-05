/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Fleet 서버 WebSocket URL (기본: ws://127.0.0.1:8081/ws) */
  readonly VITE_FLEET_WS_URL?: string;
  /** 주문 시뮬레이터 HTTP URL (기본: http://127.0.0.1:51071) */
  readonly VITE_ORDER_SIM_URL?: string;
  /** REST API base URL (기본: /api/v1) */
  readonly VITE_API_BASE_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

/** 빌드 시 vite `define` 이 채우는 앱 버전(package.json version). */
declare const __APP_VERSION__: string;
