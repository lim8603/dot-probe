import { describe, expect, it } from 'vitest';

import i18n from '../../i18n';
import type { components } from '../../api/types';
import { isPlaceGiven, placeWord, trackingChange, trackingValues } from './payloadPlace';

type PayloadInstance = components['schemas']['PayloadInstance'];

const SITE = '11111111-0000-0000-0000-000000000001';
const SEEN = '2026-12-29T02:45:31.123456Z';
const row = (over: Partial<PayloadInstance>) =>
  ({
    place_kind: 'port',
    place_id: 'pl-1',
    place_solution_id: SITE,
    last_tracked_at: SEEN,
    usage_count: 4,
    ...over,
  }) as PayloadInstance;

describe('where a payload unit is', () => {
  it('names the place by its kind, and a robot by its serial', () => {
    const t = i18n.getFixedT('ko', 'solution');
    const word = (place_kind: string, place_id: string | null) =>
      placeWord(t, { place_kind, place_id }, (id) => (id === 'robot-0001' ? 'AMR-01' : null));
    expect(word('port', 'pl-1')).toBe('포트 pl-1');
    expect(word('node', 'N8')).toBe('노드 N8');
    expect(word('robot', 'robot-0001')).toBe('로봇 AMR-01 위');
    expect(word('robot', 'deadbeef-0000')).toBe('로봇 deadbeef 위');
    // What a person wrote stands as they wrote it.
    expect(word('unknown', '창고 뒤편')).toBe('창고 뒤편');
    expect(word('unknown', null)).toBeNull();
  });

  it('sends only what was changed, so that nothing the fleets told meanwhile is undone', () => {
    const was = trackingValues(row({}));
    expect(trackingChange(row({}), was)).toBeNull();
    expect(trackingChange(row({}), { ...was, usage: '7' })).toEqual({ usage_count: 7, seen_usage_count: 4 });
    expect(trackingChange(row({}), { ...was, id: 'pl-2' })).toEqual({
      place: { kind: 'port', id: 'pl-2', solution_id: SITE },
      // To its last digit, or the server takes it for another time.
      seen_last_tracked_at: SEEN,
    });
    expect(trackingChange(row({}), { ...was, kind: 'robot', id: 'r-1' })).toEqual({
      place: { kind: 'robot', id: 'r-1', solution_id: null },
      seen_last_tracked_at: SEEN,
    });
    expect(trackingChange(row({}), { ...was, kind: 'unknown', id: ' ', usage: '0' })).toEqual({
      place: { kind: 'unknown', id: null, solution_id: null },
      seen_last_tracked_at: SEEN,
      usage_count: 0,
      seen_usage_count: 4,
    });
    // Never tracked, which has to be said as well.
    const fresh = row({ place_kind: 'unknown', place_id: null, place_solution_id: null, last_tracked_at: undefined });
    expect(trackingChange(fresh, { ...trackingValues(fresh), id: '창고' })).toMatchObject({ seen_last_tracked_at: null });
  });

  it('asks for an id of every place but an unknown one, and for the site of a port or node', () => {
    const was = trackingValues(row({}));
    expect(isPlaceGiven(was)).toBe(true);
    expect(isPlaceGiven({ ...was, id: '' })).toBe(false);
    expect(isPlaceGiven({ ...was, solutionId: '' })).toBe(false);
    expect(isPlaceGiven({ ...was, kind: 'robot', solutionId: '' })).toBe(true);
    expect(isPlaceGiven({ ...was, kind: 'unknown', id: '' })).toBe(true);
  });
});
