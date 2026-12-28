/** Live equipment state, as the fleet reports it; `leftOpen` = a door a robot left open. */
export type EquipmentLiveState = 'inUse' | 'available' | 'reserved' | 'fault' | 'offline' | 'leftOpen';

/** How an equipment's symbol shows its live state besides its colour. */
export interface EquipmentMark {
  filled: boolean;
  dashed: boolean;
  /** Drawn on the symbol: a cross or a bar inside it, or a triangle on its corner. */
  sign: 'cross' | 'bar' | 'corner' | null;
  /** The state's word stands after the name. The states that say something is wrong carry it. */
  worded: boolean;
}

/** The mark of each state. No two are alike with the colour left out. */
export const EQUIPMENT_MARKS: Readonly<Record<EquipmentLiveState, EquipmentMark>> = {
  inUse: { filled: true, dashed: false, sign: null, worded: false },
  available: { filled: false, dashed: false, sign: null, worded: false },
  reserved: { filled: false, dashed: true, sign: null, worded: false },
  fault: { filled: false, dashed: false, sign: 'cross', worded: true },
  offline: { filled: false, dashed: false, sign: 'bar', worded: true },
  leftOpen: { filled: false, dashed: false, sign: 'corner', worded: true },
};

/** Glyph of `package` (`Inventory2Outlined`), the payload icon. */
const PACKAGE_PATHS = [
  'M20 2H4c-1 0-2 .9-2 2v3.01c0 .72.43 1.34 1 1.69V20c0 1.1 1.1 2 2 2h14c.9 0 2-.9 2-2V8.7c.57-.35 1-.97 1-1.69V4c0-1.1-1-2-2-2m-1 18H5V9h14zm1-13H4V4h16z',
  'M9 12h6v2H9z',
];
/** Glyph of `lock` (`LockOutlined`). */
const LOCK_PATHS = [
  'M18 8h-1V6c0-2.76-2.24-5-5-5S7 3.24 7 6v2H6c-1.1 0-2 .9-2 2v10c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V10c0-1.1-.9-2-2-2M9 6c0-1.66 1.34-3 3-3s3 1.34 3 3v2H9zm9 14H6V10h12zm-6-3c1.1 0 2-.9 2-2s-.9-2-2-2-2 .9-2 2 .9 2 2 2',
];
/** Glyph of `alert-triangle` (`WarningAmberOutlined`). */
const ALERT_PATHS = ['M12 5.99 19.53 19H4.47zM12 2 1 21h22zm1 14h-2v2h2zm0-6h-2v4h2z'];

/** What a robot's payload badge says; see {@link payloadBadgeOf}. */
export type PayloadBadge = 'held' | 'mismatch' | 'laden';

/** The glyph of each payload badge, which tells them apart without the colour. */
export const PAYLOAD_GLYPHS: Readonly<Record<PayloadBadge, readonly string[]>> = {
  held: LOCK_PATHS,
  mismatch: ALERT_PATHS,
  laden: PACKAGE_PATHS,
};

/** Side of the grid a corner badge is drawn on. */
export const CORNER_BADGE_GRID = 30;

/** A robot's corner badge as SVG elements on {@link CORNER_BADGE_GRID}: a glyph on a rounded square. */
export function cornerBadgeSvg(fill: string, edge: string, glyph: readonly string[], ink: string): string {
  const side = CORNER_BADGE_GRID - 3;
  return (
    `<rect x="1.5" y="1.5" width="${side}" height="${side}" rx="8" fill="${fill}" stroke="${edge}" stroke-width="3"/>` +
    `<g transform="translate(6 6) scale(0.75)">${glyph.map((d) => `<path d="${d}" fill="${ink}"/>`).join('')}</g>`
  );
}

/**
 * The badge a robot's payload puts on its marker, or `null`. A hold outranks the rest: it already says
 * that the robot carries something, and it is the one a person acts on.
 */
export function payloadBadgeOf(marker: {
  payloadHold?: boolean;
  payload?: 'laden' | 'mismatch' | null;
}): PayloadBadge | null {
  return marker.payloadHold ? 'held' : (marker.payload ?? null);
}
