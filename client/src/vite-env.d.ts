/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Fleet 서버 WebSocket URL (기본: ws://127.0.0.1:8081/ws) */
  readonly VITE_FLEET_WS_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
