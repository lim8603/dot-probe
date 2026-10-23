import { describe, expect, it } from 'vitest';

import { layoutIndex } from './layoutIndex';
import { EMPTY_OVERLAY, type OverlayDocument, type OverlayLink, type OverlayPort } from './overlayTypes';

const link = (id: string, from: string, to: string) => ({ id, from, to }) as OverlayLink;
const port = (id: string, nodeId: string) => ({ id, node_id: nodeId, level: 1 }) as OverlayPort;

describe('layoutIndex', () => {
  const doc: OverlayDocument = {
    ...EMPTY_OVERLAY,
    links: [link('L1', 'A', 'B'), link('L2', 'B', 'A'), link('L3', 'B', 'C')],
    ports: [port('P1', 'A'), port('P2', 'C'), port('P3', 'A')],
  };

  it('finds objects by id and marks links that have a reverse partner', () => {
    const index = layoutIndex(doc);
    expect(index.links.get('L3')?.to).toBe('C');
    expect([...index.paired].sort()).toEqual(['L1', 'L2']);
  });

  it('groups ports by their contact node in document order', () => {
    const index = layoutIndex(doc);
    expect(index.portsByNode.get('A')?.map((p) => p.id)).toEqual(['P1', 'P3']);
    expect(index.portsByNode.get('B')).toBeUndefined();
  });

  it('builds once per document and again for a changed one', () => {
    expect(layoutIndex(doc)).toBe(layoutIndex(doc));
    const next = { ...doc, links: [link('L1', 'A', 'B')] };
    expect(layoutIndex(next).paired.size).toBe(0);
  });
});
