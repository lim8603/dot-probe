/**
 * The sides of a robot its devices sit on, held as typed: degrees from the way it heads, the left
 * positive, more than one parted by commas. Typed text rather than a list of sides, since a device
 * may sit at any angle and a value half typed must not be lost.
 */

/** Milliradians in one degree: the contract keeps the angles whole in milliradians. */
export const DEGREE_MRAD = (Math.PI / 180) * 1000;

export type RobotSide = 'front' | 'left' | 'back' | 'right';
export const ROBOT_SIDES: readonly { side: RobotSide; deg: number }[] = [
  { side: 'front', deg: 0 },
  { side: 'left', deg: 90 },
  { side: 'back', deg: 180 },
  { side: 'right', deg: -90 },
];

/** Straight back is one side, whichever way round it is said. */
const oneBack = (deg: number) => (deg === -180 ? 180 : deg);

const parts = (text: string) => text.split(/[\s,，、]+/).filter((part) => part !== '');

/** The angles typed, each once; what is not a number is `NaN`. */
export function facesTyped(text: string): number[] {
  return [...new Set(parts(text).map((part) => oneBack(Number(part))))];
}

/** The stored angles as typed. To a tenth: a quarter turn is no whole number of milliradians. */
export function facesText(mrad: readonly number[]): string {
  return mrad.map((angle) => oneBack(Math.round((angle / DEGREE_MRAD) * 10) / 10)).join(', ');
}

/** The most faces the server takes for one device or slot. */
export const FACES_MAX = 8;

/**
 * The angles typed as the contract keeps them, each once, or `null` where the text says something
 * else than angles within half a turn, or too many of them. An empty text is no faces.
 */
export function facesMrad(text: string): number[] | null {
  if (text.trim() === '') return [];
  const typed = facesTyped(text);
  if (typed.length === 0 || !typed.every((deg) => Math.abs(deg) <= 180)) return null;
  const angles = [...new Set(typed.map((deg) => Math.round(deg * DEGREE_MRAD)))];
  return angles.length <= FACES_MAX ? angles : null;
}

/** The text with the side at `deg` put in, or taken out where it is there; the rest stays as typed. */
export function toggledFace(text: string, deg: number): string {
  const typed = parts(text);
  const others = typed.filter((part) => oneBack(Number(part)) !== deg);
  return (others.length < typed.length ? others : [...typed, String(deg)]).join(', ');
}

/** The side an angle is, when it is one of the four. */
export function sideAt(deg: number): RobotSide | null {
  return ROBOT_SIDES.find((s) => s.deg === deg)?.side ?? null;
}
