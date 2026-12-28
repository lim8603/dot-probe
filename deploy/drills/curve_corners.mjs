// deploy/drills/curve_corners.mjs - the curves that round off corners, from the
// same kernel the layout editor draws them with (the committed wasm build of
// probe-world), so a seed lays down the bends an operator would draw.
//
// Reads a JSON array of corners on stdin and writes, for each, the curve that
// rounds it, the same curve driven the other way, and how far from the corner it
// meets each link (metres):
//
//   in:  [{"x": 34, "y": 21, "heading_in": 0, "heading_out": 1.5708, "radius": 1, "transition": 0}]
//   out: [{"trajectory": {...}, "reversed": {...}, "setback": 1}]
//
//   node deploy/drills/curve_corners.mjs < corners.json

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const kernel = new URL('../../client/src/wasm/probe-world/', import.meta.url);
const { initSync, curveRoundedCorner, curveReversed } = await import(new URL('probe_world.js', kernel).href);
initSync({ module: readFileSync(fileURLToPath(new URL('probe_world_bg.wasm', kernel))) });

// A PowerShell pipe may lead the text with byte order marks, one per encoder it went through.
const corners = JSON.parse(readFileSync(0, 'utf8').replace(/^﻿+/, ''));
const out = corners.map((c) => {
  const rounded = curveRoundedCorner(c.x, c.y, c.heading_in, c.heading_out, c.radius, c.transition);
  if (!rounded) throw new Error(`the corner at (${c.x}, ${c.y}) does not turn`);
  return { trajectory: rounded.trajectory, reversed: curveReversed(rounded.trajectory), setback: rounded.setback };
});
process.stdout.write(JSON.stringify(out));
