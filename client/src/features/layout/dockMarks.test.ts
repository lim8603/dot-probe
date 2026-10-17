import { describe, expect, it } from 'vitest';

import { contactCommand, ownerCommand } from './dockMarks';
import { applyCommand, revertCommand } from './editorCommands';
import { EMPTY_OVERLAY, type OverlayNode, type OverlayPort } from './overlayTypes';

const node = (id: string, constraints: string[] = []): OverlayNode => ({
  id,
  position: { x: 0, y: 0, theta: 0 },
  constraints,
});

const marksOf = (doc: { nodes: OverlayNode[] }, id: string) => doc.nodes.find((n) => n.id === id)?.constraints;

describe('dock marks', () => {
  const port: OverlayPort = { id: 'P1', node_id: 'c' };
  const doc = { ...EMPTY_OVERLAY, nodes: [node('c', ['charging-only'])], ports: [port] };

  it('marks the contact node when an equipment is given to a port already on it, in one undo step', () => {
    const owned = applyCommand(doc, ownerCommand(doc, port, 'eq-1'));
    expect(owned.ports[0].equip_id).toBe('eq-1');
    expect(marksOf(owned, 'c')).toEqual(['charging-only', 'dock', 'no-rotation']);
    expect(revertCommand(owned, ownerCommand(doc, port, 'eq-1'))).toEqual(doc);
  });

  it('leaves the node alone when the port is made physical-only or has no node', () => {
    const owned = { ...doc, ports: [{ ...port, equip_id: 'eq-1' }] };
    expect(marksOf(applyCommand(owned, ownerCommand(owned, owned.ports[0], undefined)), 'c')).toEqual(['charging-only']);
    const floating: OverlayPort = { id: 'P2' };
    const withFloating = { ...doc, ports: [port, floating] };
    expect(marksOf(applyCommand(withFloating, ownerCommand(withFloating, floating, 'eq-1')), 'c')).toEqual(['charging-only']);
  });

  it('marks the contact node when an owned port is pointed at it', () => {
    const owned: OverlayPort = { id: 'P1', equip_id: 'eq-1' };
    const loose = { ...doc, ports: [owned] };
    expect(marksOf(applyCommand(loose, contactCommand(loose, owned, 'c')), 'c')).toEqual(['charging-only', 'dock', 'no-rotation']);
  });
});
