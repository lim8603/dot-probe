import { describe, expect, it } from 'vitest';

import { NON_MODAL, pressIsOutside } from './nonModalPanel';

/** A stand-in for a DOM element holding the given nodes. */
const holding = (...nodes: object[]) => ({ contains: (node: Node | null) => nodes.includes(node as object) });

describe('non-modal map panels', () => {
  const inPanel = {} as Node;
  const onButton = {} as Node;
  const onMap = {} as Node;
  const panel = holding(inPanel);
  const anchor = holding(onButton);

  it('closes on a press on the map, not on one in the panel or on its own button', () => {
    expect(pressIsOutside(onMap, panel, anchor)).toBe(true);
    expect(pressIsOutside(inPanel, panel, anchor)).toBe(false);
    expect(pressIsOutside(onButton, panel, anchor)).toBe(false);
  });

  it('treats a press as outside while the panel is not mounted yet', () => {
    expect(pressIsOutside(onMap, null, anchor)).toBe(true);
    expect(pressIsOutside(onButton, null, anchor)).toBe(false);
  });

  it('leaves no backdrop to take the map wheel and lets pointers through the root', () => {
    expect(NON_MODAL.hideBackdrop).toBe(true);
    expect(NON_MODAL.sx.pointerEvents).toBe('none');
  });
});
