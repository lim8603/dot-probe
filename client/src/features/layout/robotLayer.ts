import Feature, { type FeatureLike } from 'ol/Feature';
import type { FrameState } from 'ol/Map';
import ViewHint from 'ol/ViewHint';
import VectorLayer from 'ol/layer/Vector';
import type { State as LayerState } from 'ol/layer/Layer';
import type { DeclutterEntry } from 'ol/render/canvas/Executor';
import type VectorSource from 'ol/source/Vector';
import RBush from 'rbush';

/** Where a robot stands and how far it reaches from its centre, in CSS px. */
export interface Outline {
  feature: FeatureLike;
  at: readonly number[];
  reach: number;
}

/** The part of a frame that places things on its canvas. */
export interface FrameView {
  pixelRatio: number;
  /** Canvas width and height in CSS px, before the canvas is turned. */
  size: readonly [number, number];
  center: readonly number[];
  resolution: number;
  rotation: number;
}

/** A robot's own box among the placed names, with the robot it keeps clear. */
interface RobotBox extends DeclutterEntry {
  robot: FeatureLike;
}

/**
 * Whom a robot's box names: nobody. OL takes the `value` of a box for a feature whose name is drawn, and a
 * press on the place of a name it dropped would pick that robot.
 */
const NOBODY = new Feature();

/**
 * The boxes no name may touch, one a robot, in the canvas pixels OL places names in.
 *
 * OL turns the whole canvas with the view and keeps what stands upright on screen upright by turning it
 * back, so in a turned view an upright square takes the box around its turned self.
 */
export function outlineBoxes(outlines: readonly Outline[], view: FrameView): RobotBox[] {
  const { pixelRatio, size, center, resolution, rotation } = view;
  const perMetre = pixelRatio / resolution;
  const left = Math.round(size[0] * pixelRatio) / 2 - center[0] * perMetre;
  const top = Math.round(size[1] * pixelRatio) / 2 + center[1] * perMetre;
  const turned = Math.abs(Math.cos(rotation)) + Math.abs(Math.sin(rotation));
  return outlines.map(({ feature, at, reach }) => {
    const x = left + at[0] * perMetre;
    const y = top - at[1] * perMetre;
    const half = reach * pixelRatio * turned;
    return { minX: x - half, minY: y - half, maxX: x + half, maxY: y + half, value: NOBODY, robot: feature };
  });
}

/**
 * The robots' layer. It keeps every name off every robot, by taking the robots' places before OL places the
 * first name.
 *
 * OL's own way is an unseen image with `declutterMode: 'obstacle'` on each robot. That image is built, placed
 * and painted like any other, on every robot and every frame, which cost more than all the alarm marks.
 */
export default class RobotLayer extends VectorLayer<VectorSource> {
  /** How far each robot reaches from its centre as last styled, CSS px. A robot without one keeps no name off. */
  readonly reaches = new WeakMap<FeatureLike, number>();
  /** The robots as last drawn. */
  private drawn: Outline[] = [];

  private standing(): Outline[] {
    const outlines: Outline[] = [];
    for (const feature of this.getSource()?.getFeatures() ?? []) {
      const reach = this.reaches.get(feature);
      const extent = feature.getGeometry()?.getExtent();
      // Copied, as the geometry writes its next place into the same array.
      if (reach !== undefined && extent) outlines.push({ feature, at: [extent[0], extent[1]], reach });
    }
    return outlines;
  }

  renderDeclutter(frameState: FrameState, layerState: LayerState): void {
    const group = this.getDeclutter();
    const trees = frameState.declutter;
    if (group && trees) {
      const { center, resolution, rotation } = frameState.viewState;
      const [minX, minY, maxX, maxY] = frameState.extent!;
      // While the map is dragged or glides OL draws the robots and their names where they stood before, though
      // they drive on. A box that drove on alone would push the robot's own name off the map.
      const held = frameState.viewHints[ViewHint.ANIMATING] || frameState.viewHints[ViewHint.INTERACTING];
      if (!held) this.drawn = this.standing();
      const tree = (trees[group] ??= new RBush<DeclutterEntry>(9));
      // In a turned view OL takes for a name the box around its turned self, which reaches over the robot
      // the name belongs to though the name itself stands clear of it. The tree is a new one every frame.
      if (rotation !== 0) {
        tree.collides = (box) =>
          tree.search(box).some((other) => (other as Partial<RobotBox>).robot !== (box as DeclutterEntry).value);
      }
      tree.load(
        outlineBoxes(this.drawn, {
          pixelRatio: frameState.pixelRatio,
          size: [(maxX - minX) / resolution, (maxY - minY) / resolution],
          center,
          resolution,
          rotation,
        }),
      );
    }
    super.renderDeclutter(frameState, layerState);
  }
}
