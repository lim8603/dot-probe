/**
 * Counters writes whose outcome is unknown, kept per robot and kind of write until it is known.
 *
 * A write the robot may have carried out must be sent again under the same request id, or the robot
 * records it twice. Closing its window, the counters window or the browser must not lose that id,
 * so the request and the input it carried are kept in this browser from before it is sent until its
 * outcome is known, or the person deliberately starts a new request.
 */

export type CountersWriteKind = 'replace' | 'baseline' | 'restore';

/** The request a write was sent under and the input it carried, without the request id. */
export type HeldWrite = { requestId: string; body: Record<string, unknown> };

const STORAGE_KEY = 'probe.counters.heldWrites';

/** What this page holds when the browser storage is closed: kept for this visit only. */
let fallback: Record<string, HeldWrite> = {};

const keyOf = (robotId: string, kind: CountersWriteKind) => `${robotId}:${kind}`;

function readAll(): Record<string, HeldWrite> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === null) return { ...fallback };
    const kept: unknown = JSON.parse(raw);
    return kept && typeof kept === 'object' && !Array.isArray(kept) ? (kept as Record<string, HeldWrite>) : {};
  } catch {
    return { ...fallback };
  }
}

function writeAll(all: Record<string, HeldWrite>) {
  fallback = all;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(all));
  } catch {
    // Private mode or a full storage: the hold lasts for this visit only.
  }
}

/** The write held for this robot and kind, or `null` when its last try is settled. */
export function heldWrite(robotId: string, kind: CountersWriteKind): HeldWrite | null {
  const held = readAll()[keyOf(robotId, kind)];
  return held && typeof held.requestId === 'string' && held.body && typeof held.body === 'object' ? held : null;
}

/** Keeps a write whose outcome is unknown, replacing any held for the same robot and kind. */
export function holdWrite(robotId: string, kind: CountersWriteKind, write: HeldWrite) {
  writeAll({ ...readAll(), [keyOf(robotId, kind)]: write });
}

/** Forgets the write held for this robot and kind: its outcome is known, or a new one begins. */
export function releaseWrite(robotId: string, kind: CountersWriteKind) {
  const all = readAll();
  const key = keyOf(robotId, kind);
  if (!(key in all)) return;
  delete all[key];
  writeAll(all);
}
