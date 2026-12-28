import { describe, expect, it } from 'vitest';
import {
  cornerRemovable,
  freeCurveCommand,
  joinCommand,
  roundCornerCommand,
  straightenCommand,
  type RoundCornerInput,
} from './curveTools';
import { applyCommand, revertCommand } from './editorCommands';
import { curveFactsOf, curveHeadingsOf } from './linkCurves';
import { EMPTY_OVERLAY, type OverlayDocument, type OverlayLink, type OverlayNode } from './overlayTypes';

const node = (id: string, x: number, y: number): OverlayNode => ({ id, position: { x, y, theta: 0 }, constraints: [] });
const link = (id: string, from: string, to: string): OverlayLink => ({ id, from, to });
const docWith = (partial: Partial<OverlayDocument>): OverlayDocument => ({ ...EMPTY_OVERLAY, ...partial });

/** A right-angle corner at N-002 (10, 0) from A (0, 0) on to B (10, 10). */
const corner = (twoWay: boolean, extra: OverlayLink[] = []) =>
  docWith({
    nodes: [node('N-001', 0, 0), node('N-002', 10, 0), node('N-003', 10, 10)],
    links: [
      link('L-001', 'N-001', 'N-002'),
      link('L-002', 'N-002', 'N-003'),
      ...(twoWay ? [link('L-003', 'N-003', 'N-002'), link('L-004', 'N-002', 'N-001')] : []),
      ...extra,
    ],
  });

const rounding = (overrides: Partial<RoundCornerInput> = {}): RoundCornerInput => ({
  node: 'N-002',
  before: 'N-001',
  after: 'N-003',
  radius: 2,
  transition: 0,
  removeCorner: true,
  ...overrides,
});

const near = (a: number, b: number) => Math.abs(a - b) < 1e-6;

/** Whether links lead from `from` to `to`. */
function reaches(doc: OverlayDocument, from: string, to: string): boolean {
  const seen = new Set([from]);
  const queue = [from];
  while (queue.length > 0) {
    const here = queue.shift()!;
    if (here === to) return true;
    for (const l of doc.links) {
      if (l.from === here && !seen.has(l.to)) {
        seen.add(l.to);
        queue.push(l.to);
      }
    }
  }
  return false;
}

describe('rounding a corner', () => {
  it('cuts both links back to tangent nodes and joins them with the arc, as one undo step', () => {
    const doc = corner(false);
    const result = roundCornerCommand(doc, rounding());
    if (!result.ok) throw new Error(result.reason);
    expect(result.setback).toBeCloseTo(2, 9);
    const after = applyCommand(doc, result.command);
    const at = (id: string) => after.nodes.find((n) => n.id === id)?.position;
    expect(after.nodes.map((n) => n.id)).toEqual(['N-001', 'N-003', 'N-004', 'N-005']);
    expect(near(at('N-004')!.x, 8) && near(at('N-004')!.y, 0)).toBe(true);
    expect(near(at('N-005')!.x, 10) && near(at('N-005')!.y, 2)).toBe(true);
    expect(after.links.map((l) => [l.id, l.from, l.to])).toEqual([
      ['L-001', 'N-001', 'N-004'],
      ['L-002', 'N-005', 'N-003'],
      ['L-003', 'N-004', 'N-005'],
    ]);
    expect(result.select).toBe('L-003');
    const facts = curveFactsOf(after.links[2].trajectory!);
    expect(facts.ok && near(facts.minRadius!, 2)).toBe(true);
    expect(revertCommand(after, result.command)).toEqual(doc);
  });

  it('rounds a one-way corner picked from either neighbour', () => {
    const doc = corner(false);
    const result = roundCornerCommand(doc, rounding({ before: 'N-003', after: 'N-001' }));
    if (!result.ok) throw new Error(result.reason);
    const curve = applyCommand(doc, result.command).links.find((l) => l.id === result.select)!;
    const headings = curveHeadingsOf(curve.trajectory!)!;
    expect(near(headings.start, 0) && near(headings.end, Math.PI / 2)).toBe(true);
  });

  it('rounds the way back too, with the same curve driven the other way', () => {
    const doc = corner(true);
    const result = roundCornerCommand(doc, rounding({ transition: 1 }));
    if (!result.ok) throw new Error(result.reason);
    const after = applyCommand(doc, result.command);
    const curves = after.links.filter((l) => l.trajectory);
    expect(curves.map((l) => [l.from, l.to])).toEqual([
      ['N-004', 'N-005'],
      ['N-005', 'N-004'],
    ]);
    const there = curveHeadingsOf(curves[0].trajectory!)!;
    const back = curveHeadingsOf(curves[1].trajectory!)!;
    expect(near(there.start, 0) && near(there.end, Math.PI / 2)).toBe(true);
    expect(near(back.start, -Math.PI / 2) && near(Math.abs(back.end), Math.PI)).toBe(true);
    expect(after.links.find((l) => l.id === 'L-003')?.to).toBe('N-005');
    expect(after.links.find((l) => l.id === 'L-004')?.from).toBe('N-004');
    expect(after.nodes.some((n) => n.id === 'N-002')).toBe(false);
  });

  it('keeps the corner node, still reached, while a branch or a port uses it', () => {
    const branch = corner(false, [link('L-009', 'N-002', 'D')]);
    branch.nodes.push(node('D', 20, 0));
    const withPort: OverlayDocument = { ...corner(false), ports: [{ id: 'P-001', node_id: 'N-002', level: 1 }] };
    for (const [doc, target] of [
      [branch, 'D'],
      [withPort, 'N-002'],
    ] as const) {
      expect(cornerRemovable(doc, rounding())).toBe(false);
      expect(reaches(doc, 'N-001', target)).toBe(true);
      const result = roundCornerCommand(doc, rounding());
      if (!result.ok) throw new Error(result.reason);
      const after = applyCommand(doc, result.command);
      expect(after.nodes.some((n) => n.id === 'N-002')).toBe(true);
      expect(reaches(after, 'N-001', target)).toBe(true);
      expect(reaches(after, 'N-002', 'N-003')).toBe(true);
      expect(revertCommand(after, result.command)).toEqual(doc);
    }
  });

  it('keeps the corner node reached when asked to, though nothing else uses it', () => {
    const doc = corner(true);
    const result = roundCornerCommand(doc, rounding({ removeCorner: false }));
    if (!result.ok) throw new Error(result.reason);
    const after = applyCommand(doc, result.command);
    for (const [from, to] of [
      ['N-001', 'N-002'],
      ['N-002', 'N-003'],
      ['N-003', 'N-002'],
      ['N-002', 'N-001'],
    ]) {
      expect(reaches(after, from, to), `${from} → ${to}`).toBe(true);
    }
  });

  it('gives the curve the stricter limits of the links it stands between, each way', () => {
    const doc = corner(true);
    const limits: Record<string, Partial<OverlayLink>> = {
      'L-001': { speed_limit: 0.2, width: 3 },
      'L-002': { speed_limit: 0.5, width: 2.5 },
      'L-003': { speed_limit: 0.8 },
      'L-004': { speed_limit: 0.3, enabled: false },
    };
    doc.links = doc.links.map((l) => ({ ...l, ...limits[l.id] }));
    const result = roundCornerCommand(doc, rounding());
    if (!result.ok) throw new Error(result.reason);
    const after = applyCommand(doc, result.command);
    const curves = after.links.filter((l) => l.trajectory);
    expect(curves[0]).toMatchObject({ speed_limit: 0.2, width: 2.5 });
    expect(curves[0].enabled).toBeUndefined();
    expect(curves[1]).toMatchObject({ speed_limit: 0.3, enabled: false });
    expect(curves[1].width).toBeUndefined();
    expect(revertCommand(after, result.command)).toEqual(doc);
  });

  it('refuses a corner whose two links drive differently', () => {
    const doc = corner(false);
    doc.links[0] = { ...doc.links[0], drive: { orientation: Math.PI, orientation_type: 'tangential' } };
    expect(roundCornerCommand(doc, rounding())).toMatchObject({ ok: false, reason: 'drivesDiffer' });
    doc.links[1] = { ...doc.links[1], drive: { orientation: Math.PI, orientation_type: 'tangential' } };
    const same = roundCornerCommand(doc, rounding());
    if (!same.ok) throw new Error(same.reason);
    const curve = applyCommand(doc, same.command).links.find((l) => l.id === same.select);
    expect(curve?.drive).toEqual({ orientation: Math.PI, orientation_type: 'tangential' });
  });

  it('says why it cannot round', () => {
    expect(roundCornerCommand(corner(false), rounding({ radius: 20 }))).toMatchObject({ ok: false, reason: 'tooLong' });
    expect(roundCornerCommand(corner(false), rounding({ radius: 0 }))).toMatchObject({ ok: false, reason: 'radius' });
    const bothInto = docWith({
      nodes: corner(false).nodes,
      links: [link('L-001', 'N-001', 'N-002'), link('L-002', 'N-003', 'N-002')],
    });
    expect(roundCornerCommand(bothInto, rounding())).toMatchObject({ ok: false, reason: 'notACorner' });
    const straight = docWith({
      nodes: [node('a', 0, 0), node('b', 5, 0), node('c', 10, 0)],
      links: [link('ab', 'a', 'b'), link('bc', 'b', 'c')],
    });
    expect(roundCornerCommand(straight, rounding({ node: 'b', before: 'a', after: 'c' }))).toMatchObject({
      ok: false,
      reason: 'doesNotTurn',
    });
    const rounded = roundCornerCommand(corner(false), rounding());
    if (!rounded.ok) throw new Error(rounded.reason);
    const curvedDoc = applyCommand(corner(false), rounded.command);
    expect(
      roundCornerCommand(curvedDoc, rounding({ node: 'N-005', before: 'N-004', after: 'N-003' })),
    ).toMatchObject({ ok: false, reason: 'curvedLink' });
  });
});

/** Lane 1 along +x at y = 0, lane 2 along +x at y = 3, and a link changing from one to the other. */
const lanes = (twoWay: boolean) =>
  docWith({
    nodes: [node('p', 0, 0), node('q', 10, 0), node('r', 22, 3), node('s', 32, 3)],
    links: [
      link('pq', 'p', 'q'),
      link('qr', 'q', 'r'),
      link('rs', 'r', 's'),
      ...(twoWay ? [link('qp', 'q', 'p'), link('rq', 'r', 'q'), link('sr', 's', 'r')] : []),
    ],
  });

describe('joining a link to its lanes', () => {
  it('turns a lane change into an S that leaves and arrives along the lanes', () => {
    for (const twoWay of [false, true]) {
      const doc = lanes(twoWay);
      const result = joinCommand(doc, 'qr');
      if (!result.ok) throw new Error(result.reason);
      const after = applyCommand(doc, result.command);
      const headings = curveHeadingsOf(after.links.find((l) => l.id === 'qr')!.trajectory!)!;
      expect(near(headings.start, 0) && near(headings.end, 0)).toBe(true);
      const twin = after.links.find((l) => l.id === 'rq');
      if (twoWay) {
        const back = curveHeadingsOf(twin!.trajectory!)!;
        expect(near(Math.abs(back.start), Math.PI) && near(Math.abs(back.end), Math.PI)).toBe(true);
      }
      expect(revertCommand(after, result.command)).toEqual(doc);
    }
  });

  it('needs one lane at each end', () => {
    const lone = docWith({ nodes: [node('a', 0, 0), node('b', 5, 1)], links: [link('ab', 'a', 'b')] });
    expect(joinCommand(lone, 'ab')).toMatchObject({ ok: false, reason: 'noLane' });
    const junction = lanes(false);
    junction.nodes.push(node('t', 10, -8));
    junction.links.push(link('tq', 't', 'q'));
    expect(joinCommand(junction, 'qr')).toMatchObject({ ok: false, reason: 'lanesDiffer' });
  });

  it('sets the link and its twin straight again', () => {
    const doc = lanes(true);
    const joined = joinCommand(doc, 'qr');
    if (!joined.ok) throw new Error(joined.reason);
    const curved = applyCommand(doc, joined.command);
    const straight = straightenCommand(curved, 'qr');
    if (!straight.ok) throw new Error(straight.reason);
    const after = applyCommand(curved, straight.command);
    expect(after.links.find((l) => l.id === 'qr')?.trajectory).toBeUndefined();
    expect(after.links.find((l) => l.id === 'rq')?.trajectory).toBeUndefined();
  });
});

describe('a free curve', () => {
  it('starts as the straight link it replaces, its twin with it, ready to be bent', () => {
    const doc = docWith({
      nodes: [node('a', 0, 0), node('b', 9, 0)],
      links: [link('ab', 'a', 'b'), link('ba', 'b', 'a')],
    });
    const result = freeCurveCommand(doc, 'ab');
    if (!result.ok) throw new Error(result.reason);
    const after = applyCommand(doc, result.command);
    const curve = after.links.find((l) => l.id === 'ab')!.trajectory!;
    expect(curve.control_points.map((c) => [c.x, c.y])).toEqual([
      [0, 0],
      [3, 0],
      [6, 0],
      [9, 0],
    ]);
    const facts = curveFactsOf(curve);
    expect(facts.ok && facts.minRadius === null && near(facts.length, 9)).toBe(true);
    const twin = after.links.find((l) => l.id === 'ba')!.trajectory!;
    expect(twin.control_points.map((c) => [c.x, c.y])).toEqual([
      [9, 0],
      [6, 0],
      [3, 0],
      [0, 0],
    ]);
    expect(revertCommand(after, result.command)).toEqual(doc);
  });
});
