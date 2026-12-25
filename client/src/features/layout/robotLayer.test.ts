import Feature from 'ol/Feature';
import type { FrameState } from 'ol/Map';
import Point from 'ol/geom/Point';
import type { State as LayerState } from 'ol/layer/Layer';
import type { DeclutterEntry } from 'ol/render/canvas/Executor';
import VectorSource from 'ol/source/Vector';
import type RBush from 'rbush';
import { describe, expect, it } from 'vitest';

import RobotLayer, { outlineBoxes, type FrameView } from './robotLayer';

const VIEW: FrameView = { pixelRatio: 2, size: [800, 600], center: [50, 20], resolution: 0.1, rotation: 0 };

describe('outlineBoxes', () => {
  const feature = new Feature();

  it('stands around the robot in canvas pixels, north up', () => {
    const [centred, away] = outlineBoxes(
      [
        { feature, at: [50, 20], reach: 10 },
        { feature, at: [60, 25], reach: 10 },
      ],
      VIEW,
    );
    // The canvas is 1600 by 1200 at two pixels a CSS px.
    expect(centred).toMatchObject({ minX: 780, minY: 580, maxX: 820, maxY: 620, robot: feature });
    // Ten metres east is 100 CSS px right, five north 50 up.
    expect(away).toMatchObject({ minX: 980, minY: 480, maxX: 1020, maxY: 520, robot: feature });
  });

  it('grows with the turn of the view, as an upright square does on a turned canvas', () => {
    const [box] = outlineBoxes([{ feature, at: [50, 20], reach: 10 }], { ...VIEW, rotation: Math.PI / 4 });
    expect((box.maxX - box.minX) / 2).toBeCloseTo(20 * Math.SQRT2);
    expect((box.maxY + box.minY) / 2).toBeCloseTo(600);
  });
});

describe('RobotLayer', () => {
  const REACH = 10.5;
  const robot = new Feature(new Point([0, 0]));
  const other = new Feature(new Point([3, 0]));

  /** The tree OL places the names in, with the robots' places taken, on a map turned by `degrees`. */
  function placed(degrees: number): RBush<DeclutterEntry> {
    const layer = new RobotLayer({ source: new VectorSource({ features: [robot, other] }) });
    layer.setDeclutter('names');
    for (const feature of [robot, other]) layer.reaches.set(feature, REACH);
    const frame = {
      pixelRatio: 1,
      declutter: {} as Record<string, RBush<DeclutterEntry>>,
      extent: [-4, -3, 4, 3],
      viewHints: [0, 0],
      viewState: { center: [0, 0], resolution: 0.01, rotation: (degrees * Math.PI) / 180 },
    };
    layer.renderDeclutter(frame as unknown as FrameState, {} as LayerState);
    return frame.declutter.names;
  }

  /** OL's box for a 60 by 16 px name 2 px under the robot at the centre, upright on a turned map. */
  function nameBox(degrees: number, owner: Feature): DeclutterEntry {
    const turn = (-degrees * Math.PI) / 180;
    const corners = [-30, 30].flatMap((x) => [REACH + 2, REACH + 18].map((y) => [x, y]));
    const xs = corners.map(([x, y]) => 400 + x * Math.cos(turn) - y * Math.sin(turn));
    const ys = corners.map(([x, y]) => 300 + x * Math.sin(turn) + y * Math.cos(turn));
    return { minX: Math.min(...xs), minY: Math.min(...ys), maxX: Math.max(...xs), maxY: Math.max(...ys), value: owner };
  }

  it('leaves a robot its own name however the map is turned, and keeps the names of others off it', () => {
    for (let degrees = 0; degrees < 360; degrees += 5) {
      const tree = placed(degrees);
      expect(tree.collides(nameBox(degrees, robot)), `own name at ${degrees}`).toBe(false);
      // The same place, over the robot's box once turned, is not another robot's or a node's to take.
      if (degrees % 90 === 45) expect(tree.collides(nameBox(degrees, other)), `another name at ${degrees}`).toBe(true);
    }
  });

  it('names no robot by its place, so a press where a dropped name would stand picks none', () => {
    const named = placed(0).all().map((box) => box.value);
    expect(named).toHaveLength(2);
    expect(named).not.toContain(robot);
    expect(named).not.toContain(other);
  });
});
