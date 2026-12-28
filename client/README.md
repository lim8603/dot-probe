# Probe console

The web console of the Solution and fleet servers: React, TypeScript, Vite, MUI and
OpenLayers.

```bash
npm ci
npm run dev        # http://localhost:5173, against the servers on this machine
npm run lint
npx vitest run     # unit tests
npm run e2e        # browser tests; what they need is in playwright.config.ts
```

The addresses of the servers come from the variables in `.env.example`.

Generated, not written by hand: `src/api/generated*.ts` (`npm run gen:api`,
`npm run gen:api:fleet`) and `src/wasm/` (`npm run gen:wasm`).
