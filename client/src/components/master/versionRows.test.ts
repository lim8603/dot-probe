import { describe, expect, it } from 'vitest';
import { pinNoteFor, sortNewestFirst, toVersionRow } from './versionRows';

describe('toVersionRow', () => {
  it('reads publisher and references, and calls a plain save a save', () => {
    const row = toVersionRow({
      version: 2,
      created_at: '2026-09-07T01:02:03Z',
      created_by_name: 'admin',
      referenced_by: 3,
    });
    expect(row).toEqual({
      version: 2,
      publishedAt: '2026-09-07T01:02:03Z',
      publishedBy: 'admin',
      origin: { kind: 'save' },
      references: 3,
    });
  });

  it('turns restored_from into a restore origin and a missing publisher into null', () => {
    const row = toVersionRow({ version: 3, created_at: 'x', restored_from: 1, referenced_by: 0 });
    expect(row.origin).toEqual({ kind: 'restored', from: 1 });
    expect(row.publishedBy).toBeNull();
  });
});

describe('sortNewestFirst', () => {
  it('puts the highest version first without mutating the input', () => {
    const input = [{ version: 1 }, { version: 3 }, { version: 2 }];
    expect(sortNewestFirst(input).map((r) => r.version)).toEqual([3, 2, 1]);
    expect(input.map((r) => r.version)).toEqual([1, 3, 2]);
  });
});

describe('pinNoteFor', () => {
  const refs = [
    { lifecycle: 'live', version: 2 },
    { lifecycle: 'retired', version: 2 },
    { lifecycle: 'live', version: 1 },
    { lifecycle: 'draft', version: null },
  ];

  it('counts only non-draft solutions pinning exactly the head', () => {
    expect(pinNoteFor(refs, 2)).toEqual({ count: 2, next: 3 });
  });

  it('is null when nothing pins the head — the save lands in place', () => {
    expect(pinNoteFor(refs, 3)).toBeNull();
    expect(pinNoteFor([], 1)).toBeNull();
  });
});
