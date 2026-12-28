/**
 * Vitest setup: loads the committed curve kernel module from disk, as the app's start does over the
 * network, so code under test calls the same kernel the console runs.
 */
import { readFileSync } from 'node:fs';

import { initSync } from '../src/wasm/probe-world/probe_world.js';

initSync({ module: readFileSync(new URL('../src/wasm/probe-world/probe_world_bg.wasm', import.meta.url)) });
