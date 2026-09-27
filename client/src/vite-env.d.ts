/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Fleet server WebSocket URL, or a redundant pair's two separated by commas (default `ws://127.0.0.1:8081/ws`). */
  readonly VITE_FLEET_WS_URL?: string;
  /** Order simulator HTTP URL (default `http://127.0.0.1:21071`). */
  readonly VITE_ORDER_SIM_URL?: string;
  /** REST API base URL (default `/api/v1`). */
  readonly VITE_API_BASE_URL?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

/** App version (package.json `version`), filled in at build time by the vite `define`. */
declare const __APP_VERSION__: string;
