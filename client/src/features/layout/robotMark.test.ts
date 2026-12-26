import { describe, expect, it } from 'vitest';

import { ROBOT_KINDS } from '../master/robotKind';
import {
  KIND_DETAIL_MIN_PX,
  robotArrowSrc,
  robotGlyphSrc,
  robotMarkOf,
  robotMarkParts,
  robotNotchSrc,
} from './robotMark';

describe('robotMarkOf', () => {
  it('gives every master data kind a mark, AMR keeping the plain arrow', () => {
    const marks = Object.fromEntries(ROBOT_KINDS.map((kind) => [kind, robotMarkOf(kind)]));
    expect(marks).toEqual({
      agv: 'arrowBar',
      amr: 'arrow',
      forklift: 'fork',
      cobot: 'arm',
      manipulator: 'arm',
      humanoid: 'figure',
      quadruped: 'paw',
    });
  });

  it('draws a robot of unknown kind as the plain arrow', () => {
    expect(robotMarkOf(null)).toBe('arrow');
    expect(robotMarkOf(undefined)).toBe('arrow');
    expect(robotMarkOf('hovercraft')).toBe('arrow');
  });
});

describe('robotMarkParts', () => {
  const full = 21;
  const least = 21 * 0.6;

  it('keeps the threshold between the least and the full disc size', () => {
    expect(least).toBeLessThan(KIND_DETAIL_MIN_PX);
    expect(full).toBeGreaterThanOrEqual(KIND_DETAIL_MIN_PX);
  });

  it('parts AMR and AGV by the bar at full size only', () => {
    expect(robotMarkParts('arrow', full)).toEqual({ arrow: 'plain', glyph: false, notch: false });
    expect(robotMarkParts('arrowBar', full)).toEqual({ arrow: 'bar', glyph: false, notch: false });
    expect(robotMarkParts('arrowBar', least)).toEqual({ arrow: 'plain', glyph: false, notch: false });
  });

  it('gives moving glyph kinds a notch for the heading, kept when the glyph drops', () => {
    for (const mark of ['fork', 'figure', 'paw'] as const) {
      expect(robotMarkParts(mark, full)).toEqual({ arrow: null, glyph: true, notch: true });
      expect(robotMarkParts(mark, least)).toEqual({ arrow: null, glyph: false, notch: true });
    }
  });

  it('gives a fixed arm no heading at all', () => {
    expect(robotMarkParts('arm', full)).toEqual({ arrow: null, glyph: true, notch: false });
    expect(robotMarkParts('arm', least)).toEqual({ arrow: null, glyph: false, notch: false });
  });
});

describe('marker images', () => {
  it('has a glyph for every glyph mark and none for the arrows', () => {
    expect(robotGlyphSrc('arrow')).toBeNull();
    expect(robotGlyphSrc('arrowBar')).toBeNull();
    const glyphs = (['fork', 'figure', 'paw', 'arm'] as const).map((mark) => robotGlyphSrc(mark));
    for (const glyph of glyphs) expect(glyph).toMatch(/^data:image\/svg\+xml/);
    expect(new Set(glyphs).size).toBe(4);
  });

  it('draws the AGV arrow apart from the AMR one', () => {
    expect(robotArrowSrc('bar')).not.toBe(robotArrowSrc('plain'));
    expect(decodeURIComponent(robotArrowSrc('bar'))).toContain('<rect');
  });

  it('draws arrow and glyph in the ink asked for, one image each', () => {
    for (const draw of [(ink: string) => robotArrowSrc('plain', ink), (ink: string) => robotGlyphSrc('fork', ink)!]) {
      expect(decodeURIComponent(draw('#2e7d32'))).toContain('fill="#2e7d32"');
      expect(draw('#2e7d32')).toBe(draw('#2e7d32'));
      expect(draw('#2e7d32')).not.toBe(draw('#1565c0'));
    }
  });

  it('reuses one notch image per colour and size', () => {
    const a = robotNotchSrc('#1565c0', '#fff', 10.5, 44);
    expect(robotNotchSrc('#1565c0', '#fff', 10.5, 44)).toBe(a);
    expect(robotNotchSrc('#d32f2f', '#fff', 10.5, 44)).not.toBe(a);
    // The tip stays on the grid even for the selected, larger disc.
    expect(decodeURIComponent(robotNotchSrc('#1565c0', '#fff', 13, 44))).toContain('M22 2 ');
  });
});
