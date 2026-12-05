import type { TFunction } from 'i18next';

/**
 * How the map marks a robot under the fleet's flow cap: `slowed` while the cap lets it drive,
 * `stood` while a cap of zero holds it on its way.
 *
 * Flow regulation is the fleet's normal work, not an abnormality, so the mark stays small; zero is
 * still told apart by shape, because a robot standing on its route reads as stuck otherwise.
 */
export type SpeedCapMark = 'slowed' | 'stood';

/** The mark for the cap the robot says it holds (m/s); none without a cap or on an older frame. */
export function speedCapMark(mps: number | null | undefined): SpeedCapMark | null {
  if (typeof mps !== 'number') return null;
  return mps > 0 ? 'slowed' : 'stood';
}

/** The cap's value as the popup says it: a speed, or standing for a cap of zero. */
export function speedCapValue(t: TFunction<'fleet'>, mps: number): string {
  return mps > 0 ? t('popup.speedCapValue', { mps: mps.toFixed(2) }) : t('popup.speedCapStood');
}
