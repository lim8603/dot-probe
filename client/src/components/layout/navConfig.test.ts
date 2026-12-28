import { describe, expect, it } from 'vitest';
import { ROLE_LADDER } from '../../features/auth/authTypes';
import enCommon from '../../locales/en/common.json';
import koCommon from '../../locales/ko/common.json';
import zhCommon from '../../locales/zh/common.json';
import { NAV_SECTIONS, isUnreleasedPath, navItemsFor, navSectionsFoldedFor } from './navConfig';

const items = NAV_SECTIONS.flatMap((section) => section.items);

describe('the menu a role sees', () => {
  const menu = (role: (typeof ROLE_LADDER)[number]) =>
    Object.fromEntries(NAV_SECTIONS.map((section) => [section.key, navItemsFor(section, role).map((item) => item.key)]));

  it('is the same for all but simulation, which an administrator and above has', () => {
    const reads = {
      operations: ['fleet', 'analysis'],
      design: ['solutions', 'backgrounds'],
      assets: ['robots', 'equipments', 'protocols'],
      work: ['jobTemplates', 'workInstructions', 'payloads', 'payloadTags'],
      system: ['swPackages', 'fleetPairs', 'users', 'organizations', 'settings'],
    };
    const writes = { ...reads, design: ['solutions', 'backgrounds', 'orderSim'] };
    expect(menu('operator')).toEqual(reads);
    expect(menu('manager')).toEqual(reads);
    expect(menu('administrator')).toEqual(writes);
    expect(menu('developer')).toEqual(writes);
  });

  it('has no section with one item alone', () => {
    for (const role of ROLE_LADDER) {
      for (const [section, keys] of Object.entries(menu(role))) expect(keys.length, `${role} ${section}`).toBeGreaterThan(1);
    }
  });

  it('starts with what is seldom opened folded for a role that changes no definitions', () => {
    for (const role of ['operator', 'manager'] as const) expect(navSectionsFoldedFor(role)).toEqual(['assets', 'work', 'system']);
    for (const role of ['administrator', 'developer'] as const) expect(navSectionsFoldedFor(role)).toEqual([]);
  });

  it.each([
    ['ko', koCommon.nav],
    ['en', enCommon.nav],
    ['zh', zhCommon.nav],
  ])('has no word twice in %s, headers included', (_, nav) => {
    const words = NAV_SECTIONS.flatMap((section) => [
      nav.section[section.key],
      ...navItemsFor(section, 'developer').map((item) => nav[item.key]),
    ]);
    expect(new Set(words).size).toBe(words.length);
  });
});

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
