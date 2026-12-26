import { describe, expect, it } from 'vitest';

import { discBodySvg, slashSvg, statusMarkOf } from './statusMark';

const STATUSES = ['Ready', 'Working', 'Charging', 'Fault', 'Offline', 'Starting'] as const;

describe('statusMarkOf', () => {
  it('draws no two statuses alike, colour left out', () => {
    // One colour for all: what is left is the shape.
    const shapes = STATUSES.map((status) => {
      const { body, mark } = statusMarkOf(status);
      return `${discBodySvg({ body, fill: '#000', paper: '#fff', edge: '#fff', radius: 10.5 }, 22, '')}|${mark}`;
    });
    expect(new Set(shapes).size).toBe(STATUSES.length);
  });

  it('draws a robot of no status, or one it does not know, as a plain disc', () => {
    expect(statusMarkOf(null)).toEqual({ body: 'solid', mark: null });
    expect(statusMarkOf('Later' as never)).toEqual({ body: 'solid', mark: null });
  });
});

describe('discBodySvg', () => {
  const look = { fill: '#111111', paper: '#eeeeee', edge: '#ffffff', radius: 10 };

  it('puts what is asked of the outline on the outermost shape alone', () => {
    for (const body of ['solid', 'hollow', 'open', 'cornered'] as const) {
      const svg = discBodySvg({ ...look, body }, 22, 'data-outline="1"');
      expect(svg.match(/data-outline/g), body).toHaveLength(1);
      expect(svg.indexOf('data-outline'), body).toBeLessThan(svg.indexOf('/>'));
    }
  });
});

describe('slashSvg', () => {
  it('reaches past the rim, so the outline changes with it', () => {
    const [x, y] = /M([\d.]+) ([\d.]+)L/.exec(slashSvg('#000', '#fff', 10, 22))!.slice(1).map(Number);
    expect(Math.hypot(22 - x, 22 - y)).toBeGreaterThan(10 + 2);
  });
});
