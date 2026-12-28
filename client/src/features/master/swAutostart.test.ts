import { describe, expect, it } from 'vitest';

import {
  changedFields,
  draftOf,
  draftOverride,
  draftValid,
  draftValues,
  keptInstalls,
  neighborsOf,
  overrideChanged,
  ownedFields,
  parseBounded,
} from './swAutostart';

const pkg = { enabled: true, start_delay_secs: 5, start_order: 10, after_agent_restart: false };

describe('parseBounded', () => {
  it('takes whole numbers from 0 to the bound and nothing else', () => {
    expect(parseBounded(' 3600 ', 3600)).toBe(3600);
    expect(parseBounded('0', 3600)).toBe(0);
    expect(parseBounded('3601', 3600)).toBeNull();
    expect(parseBounded('-1', 3600)).toBeNull();
    expect(parseBounded('1.5', 3600)).toBeNull();
    expect(parseBounded('', 3600)).toBeNull();
  });
});

describe('a package draft', () => {
  it('stands for the typed values and blocks saving while a number is out of range', () => {
    const draft = draftOf(pkg);
    draft.values.start_order = '20';
    expect(draftValues(draft, pkg)).toEqual({ ...pkg, start_order: 20 });
    expect(changedFields(pkg, draftValues(draft, pkg)!)).toEqual(['start_order']);

    draft.values.start_delay_secs = '3601';
    expect(draftValid(draft)).toBe(false);
    expect(draftValues(draft, pkg)).toBeNull();
  });
});

describe('an install draft', () => {
  it('sends null for every field it follows and its own value for the rest', () => {
    const own = ownedFields({ start_delay_secs: 30 });
    const draft = draftOf({ ...pkg, start_delay_secs: 30 }, own);
    expect(draftOverride(draft, pkg)).toEqual({
      enabled: null,
      start_delay_secs: 30,
      start_order: null,
      after_agent_restart: null,
    });
    expect(draftValues(draft, { ...pkg, start_order: 99 })?.start_order).toBe(99);
  });

  it('ignores a bad number in a field it follows', () => {
    const draft = draftOf(pkg, ownedFields({}));
    draft.values.start_order = 'x';
    expect(draftValid(draft)).toBe(true);
  });

  it('counts a cleared override as a change, and null and absent as the same', () => {
    expect(overrideChanged({ start_order: 5 }, { start_order: null })).toBe(true);
    expect(overrideChanged({}, { enabled: null, start_order: null })).toBe(false);
  });
});

describe('neighborsOf', () => {
  const others = [
    { name: 'db', order: 5 },
    { name: 'broker', order: 5 },
    { name: 'sim', order: 1 },
    { name: 'fleet', order: 10 },
    { name: 'console', order: 20 },
    { name: 'report', order: 30 },
  ];

  it('names only the nearest number on each side and every program on the same number', () => {
    expect(neighborsOf(10, others)).toEqual({ before: ['db', 'broker'], together: ['fleet'], after: ['console'] });
  });

  it('leaves a side empty when nothing starts there', () => {
    expect(neighborsOf(0, others).before).toEqual([]);
    expect(neighborsOf(40, others).after).toEqual([]);
  });
});

describe('keptInstalls', () => {
  it('lists the installs that set a changed field for themselves, with those fields only', () => {
    const rows = [
      { host_name: 'robot-1', autostart_overridden: ['start_order', 'enabled'] },
      { host_name: 'robot-2', autostart_overridden: ['start_delay_secs'] },
      { host_name: 'robot-3', autostart_overridden: [] },
    ];
    expect(keptInstalls(rows, ['start_order'])).toEqual([{ host: 'robot-1', fields: ['start_order'] }]);
    expect(keptInstalls(rows, ['after_agent_restart'])).toEqual([]);
  });
});
