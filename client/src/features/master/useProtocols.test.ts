import { afterEach, describe, expect, it, vi } from 'vitest';

import { MAX_PAGE_SIZE } from '../../api/pages';
import {
  cloneBody,
  cycleBranchCell,
  cycleEquipmentCell,
  equipmentCellOf,
  fetchProtocols,
  mapSignalNames,
  type ProtocolBody,
} from './useProtocols';

/** Serves `total` protocol rows with pages clamped to the server cap. */
function stubServer(total: number) {
  const fn = vi.fn(async (input: string | URL | Request) => {
    const url = new URL(String(input), 'http://localhost');
    const page = Number(url.searchParams.get('page') ?? 0);
    const pageSize = Math.min(Number(url.searchParams.get('page_size') ?? 20), MAX_PAGE_SIZE);
    const start = page * pageSize;
    const items = Array.from({ length: Math.max(0, Math.min(pageSize, total - start)) }, (_, i) => ({
      id: `p${start + i}`,
    }));
    return new Response(JSON.stringify({ items, page, page_size: pageSize, total }), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });
  });
  vi.stubGlobal('fetch', fn);
  return fn;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('fetchProtocols', () => {
  it('offers every protocol of an organization, not just the first server page', async () => {
    const fetchFn = stubServer(130);
    const rows = await fetchProtocols({ organization_id: 'org-1' });
    expect(rows).toHaveLength(130);
    const second = new URL(String(fetchFn.mock.calls[1][0]), 'http://localhost');
    expect(second.searchParams.get('page')).toBe('1');
    expect(second.searchParams.get('filter[organization_id]')).toBe('org-1');
  });
});

/** A bidirectional body whose equipment signal `MAT` is named in every place a stage can name it. */
function forkedBody(): ProtocolBody {
  return {
    signals: {
      robot_to_equipment: [{ bit: 1, name: 'VALID', behavior: 'LEVEL_HOLD' }],
      equipment_to_robot: [{ bit: 4, name: 'MAT', behavior: 'STATE_MIRROR', role: 'material' }],
    },
    stages: [{ name: 's0', expect: ['MAT'], output: ['VALID'], timeout_s: 10, action: 'dock' }],
    branches: [
      {
        key: 'transfer',
        name: 'transfer',
        when: ['MAT'],
        stages: [{ name: 's1', expect: [], expect_off: ['MAT'], output: ['VALID'], timeout_s: 10 }],
      },
    ],
  };
}

describe('mapSignalNames', () => {
  it('renames an equipment signal in the shared stages, every branch stage and every branch condition', () => {
    const next = mapSignalNames(forkedBody(), 'equipment_to_robot', (names) =>
      names.map((n) => (n === 'MAT' ? 'LOAD' : n)),
    );
    expect(next.stages[0].expect).toEqual(['LOAD']);
    expect(next.branches?.[0].when).toEqual(['LOAD']);
    expect(next.branches?.[0].stages[0].expect_off).toEqual(['LOAD']);
    expect(next.stages[0].output).toEqual(['VALID']);
  });

  it('keeps the branches and the stage actions when a robot signal is removed', () => {
    const next = mapSignalNames(forkedBody(), 'robot_to_equipment', (names) => names.filter((n) => n !== 'VALID'));
    expect(next.branches).toHaveLength(1);
    expect(next.branches?.[0].stages[0].output).toEqual([]);
    expect(next.branches?.[0].when).toEqual(['MAT']);
    expect(next.stages[0].action).toBe('dock');
  });
});

describe('cloneBody', () => {
  it('copies expect_off so editing the copy leaves the template alone', () => {
    const template = forkedBody();
    const copy = cloneBody(template);
    copy.branches?.[0].stages[0].expect_off?.push('X');
    expect(template.branches?.[0].stages[0].expect_off).toEqual(['MAT']);
  });
});

describe('an equipment-to-robot chart cell', () => {
  const stage = { name: 's', output: [], expect: ['READY'], timeout_s: 10 };

  it('reads on from expect, off from expect_off and anything else as either', () => {
    const marked = { ...stage, expect_off: ['MAT'] };
    expect(equipmentCellOf(marked, 'READY')).toBe('on');
    expect(equipmentCellOf(marked, 'MAT')).toBe('off');
    expect(equipmentCellOf(marked, 'PAUSE')).toBe('any');
  });

  it('turns from either to on, to off and back to either, never naming a signal in both lists', () => {
    const on = cycleEquipmentCell(stage, 'MAT');
    expect(on).toEqual({ ...stage, expect: ['READY', 'MAT'] });
    const off = cycleEquipmentCell(on, 'MAT');
    expect(off).toEqual({ ...stage, expect: ['READY'], expect_off: ['MAT'] });
    // An emptied off list is left out, as the server never writes one.
    expect(cycleEquipmentCell(off, 'MAT')).toEqual(stage);
  });

  it('keeps the other off signals when one leaves the list', () => {
    const two = { ...stage, expect_off: ['MAT', 'LOAD'] };
    expect(cycleEquipmentCell(two, 'MAT')).toEqual({ ...stage, expect_off: ['LOAD'] });
  });
});

describe('a branch stage cell', () => {
  const first = { name: 's0', output: [], expect: ['L_REQ'], timeout_s: 10 };

  it('keeps a signal that picks the branch on in its first stage, so the save is not refused', () => {
    expect(cycleBranchCell(first, 0, 'L_REQ', ['L_REQ'])).toBe(first);
  });

  it('turns every other cell as a shared stage does', () => {
    expect(cycleBranchCell(first, 0, 'MAT', ['L_REQ'])).toEqual({ ...first, expect: ['L_REQ', 'MAT'] });
    expect(cycleBranchCell(first, 1, 'L_REQ', ['L_REQ'])).toEqual({ ...first, expect: [], expect_off: ['L_REQ'] });
  });
});
