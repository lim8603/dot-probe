import { describe, expect, it } from 'vitest';
import { NAV_SECTIONS, isUnreleasedPath } from './navConfig';

const items = NAV_SECTIONS.flatMap((section) => section.items);

describe('entries kept out of this release', () => {
  it('are the three screens not built yet', () => {
    expect(items.filter((item) => item.unreleased).map((item) => item.path)).toEqual([
      '/solutions/compare',
      '/simulation/robots',
      '/simulation/environment',
    ]);
  });

  it('match their address and the pages under it, and nothing else', () => {
    expect(isUnreleasedPath('/solutions/compare')).toBe(true);
    expect(isUnreleasedPath('/simulation/robots')).toBe(true);
    expect(isUnreleasedPath('/simulation/environment/x')).toBe(true);
    // A released entry sharing a prefix stays open: the solution list and a solution's detail.
    expect(isUnreleasedPath('/solutions')).toBe(false);
    expect(isUnreleasedPath('/solutions/0b5c')).toBe(false);
    expect(isUnreleasedPath('/simulation/orders')).toBe(false);
    expect(isUnreleasedPath('/simulation/robotsets')).toBe(false);
  });
});

describe('entries removed', () => {
  it('leave no menu item for deployment or rules', () => {
    const paths = items.map((item) => item.path);
    expect(paths).not.toContain('/solutions/deploy');
    expect(paths).not.toContain('/rules');
  });
});
