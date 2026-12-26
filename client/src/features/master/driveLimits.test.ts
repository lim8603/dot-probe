import { describe, expect, it } from 'vitest';
import type { components } from '../../api/types';
import {
  DEFAULT_STABILITY_MARGIN,
  EMPTY_DECLARED,
  computeDriveLimits,
  declaredFromDraft,
  declaredOf,
  draftOf,
  loadInputOf,
  pairChanges,
  robotDriveBody,
  robotDriveDraftOf,
  robotInputOf,
} from './driveLimits';

type RobotModel = components['schemas']['RobotModel'];
type Payload = components['schemas']['Payload'];
type PayloadTag = components['schemas']['PayloadTag'];

// The generated types say nothing of the JSON columns' shape, so fixtures are written as plain objects.
const model = (patch: Record<string, unknown>) => ({ drive_profile: {}, ...patch }) as unknown as RobotModel;
const payload = (patch: Record<string, unknown>) =>
  ({ name: 'tote', tag_ids: [], drive_limits: {}, ...patch }) as unknown as Payload;
const tag = (patch: Record<string, unknown>) => ({ id: 't1', name: 'open', drive_limits: {}, ...patch }) as unknown as PayloadTag;

describe('declaredOf', () => {
  it('reads limits and bands and drops what the kernel would not', () => {
    expect(
      declaredOf({
        limits: { speed_mps: 0.8, lateral_jerk_mps3: 'x', nope: 1 },
        bands: [{ low_mps: 0.3, high_mps: 0.5, min_accel_mps2: 0.4 }, { low_mps: 1 }],
      }),
    ).toEqual({ limits: { speed_mps: 0.8 }, bands: [{ low_mps: 0.3, high_mps: 0.5, min_accel_mps2: 0.4 }] });
    expect(declaredOf({})).toEqual(EMPTY_DECLARED);
    expect(declaredOf(null)).toEqual(EMPTY_DECLARED);
  });
});

describe('declaredFromDraft', () => {
  it('round-trips through the draft', () => {
    const declared = { limits: { speed_mps: 0.8, jerk_mps3: 0.5 }, bands: [{ low_mps: 0, high_mps: 0.2, min_accel_mps2: 0.3 }] };
    expect(declaredFromDraft(draftOf(declared))).toEqual({ declared, errors: null });
  });

  it('refuses a zero limit and bands out of order, and drops an empty band row', () => {
    const draft = draftOf(EMPTY_DECLARED);
    draft.limits.speed_mps = '0';
    draft.limits.accel_mps2 = 'fast';
    draft.bands = [
      { low: '0.5', high: '0.3', accel: '0.4' },
      { low: '', high: '', accel: '' },
      { low: '0.1', high: '', accel: '0.4' },
      { low: '0.1', high: '0.2', accel: '0' },
    ];
    const { errors } = declaredFromDraft(draft);
    expect(errors).toEqual({
      limits: { speed_mps: 'limit', accel_mps2: 'limit' },
      bands: ['order', null, 'number', 'accel'],
    });
  });
});

describe('robot model drive draft', () => {
  const pairRow = (payload_id: string, drive_limits: unknown) =>
    ({ payload_id, drive_limits }) as unknown as components['schemas']['PayloadLimits'];

  it('writes the profile and body back as numbers, empty fields as nothing', () => {
    const draft = robotDriveDraftOf(model({ drive_profile: { speed_mps: 1.2 }, body_mass_kg: 80, deck_height_mm: 300 }), []);
    expect(draft.body.support_width_mm).toBe('');
    expect(robotDriveBody(draft)).toEqual({
      body: { drive_profile: { speed_mps: 1.2 }, body_mass_kg: 80, support_width_mm: null, deck_height_mm: 300, body_cog_height_mm: null, stability_margin: null },
    });
  });

  it('refuses a fractional length and a zero axis', () => {
    const draft = robotDriveDraftOf(model({}), []);
    draft.body.deck_height_mm = '12.5';
    draft.profile.decel_mps2 = '0';
    expect(robotDriveBody(draft)).toEqual({ errors: { profile: { decel_mps2: 'limit' }, body: { deck_height_mm: true } } });
  });

  it('takes a stability margin above zero and up to one', () => {
    const draft = robotDriveDraftOf(model({ stability_margin: 0.4 }), []);
    expect(draft.body.stability_margin).toBe('0.4');
    for (const good of ['0.05', '1']) {
      draft.body.stability_margin = good;
      expect(robotDriveBody(draft)).toMatchObject({ body: { stability_margin: Number(good) } });
    }
    for (const bad of ['0', '1.1', 'half']) {
      draft.body.stability_margin = bad;
      expect(robotDriveBody(draft)).toEqual({ errors: { profile: {}, body: { stability_margin: true } } });
    }
  });

  it('writes only the overrides that changed and removes the ones dropped', () => {
    const before = [pairRow('a', { limits: { speed_mps: 0.5 }, bands: [] }), pairRow('b', { limits: { jerk_mps3: 1 }, bands: [] })];
    const draft = robotDriveDraftOf(model({}), before);
    delete draft.pairs.b;
    draft.pairs.c = { limits: { speed_mps: 0.3 }, bands: [] };
    expect(pairChanges(before, draft.pairs)).toEqual({ put: [['c', { limits: { speed_mps: 0.3 }, bands: [] }]], remove: ['b'] });
  });
});

describe('computeDriveLimits', () => {
  it('drives by the default margin the screen names when a model has none', () => {
    const body = { body_mass_kg: 100, support_width_mm: 500, deck_height_mm: 400, body_cog_height_mm: 200, max_payload_kg: 100 };
    const load = loadInputOf(payload({ weight_kg: 50, length_mm: 300, width_mm: 300, height_mm: 1200 }), [], EMPTY_DECLARED);
    const lateral = (stability_margin: number | null) => {
      const outcome = computeDriveLimits(robotInputOf(model({ ...body, stability_margin })), load);
      return outcome.ok ? outcome.limits.axes.lateral_accel_mps2?.value : outcome.reason;
    };
    expect(lateral(null)).toBeGreaterThan(0);
    expect(lateral(null)).toBe(lateral(DEFAULT_STABILITY_MARGIN));
    expect(lateral(null)).not.toBe(lateral(1));
  });

  it('names the site tuning, the payload, its tag and the pair as the robot would', () => {
    const robot = robotInputOf(model({ drive_profile: { speed_mps: 1.5, accel_mps2: 0.8, lateral_accel_mps2: 1 } }));
    const tags = [tag({ drive_limits: { limits: { lateral_accel_mps2: 0.3 }, bands: [] } })];
    const load = payload({ drive_limits: { limits: { speed_mps: 1.0 }, bands: [] }, tag_ids: ['t1'] });

    const plain = computeDriveLimits(robot, loadInputOf(load, tags, EMPTY_DECLARED));
    expect(plain.ok).toBe(true);
    if (!plain.ok) return;
    expect(plain.limits.axes.speed_mps).toEqual({ value: 1.0, source: { kind: 'pinned', payload: 'tote' } });
    expect(plain.limits.axes.accel_mps2).toEqual({ value: 0.8, source: { kind: 'site_tuning' } });
    expect(plain.limits.axes.lateral_accel_mps2).toEqual({
      value: 0.3,
      source: { kind: 'tag', payload: 'tote', tag: 'open' },
    });
    expect(plain.limits.axes.jerk_mps3 ?? null).toBeNull();

    const paired = computeDriveLimits(robot, loadInputOf(load, tags, { limits: { speed_mps: 0.6 }, bands: [] }));
    expect(paired.ok && paired.limits.axes.speed_mps).toEqual({ value: 0.6, source: { kind: 'pair', payload: 'tote' } });
  });

  it('scales the force-bound axes by gross mass when both masses are known', () => {
    const robot = robotInputOf(model({ drive_profile: { accel_mps2: 1.0 }, body_mass_kg: 100, max_payload_kg: 100 }));
    const outcome = computeDriveLimits(robot, loadInputOf(payload({ weight_kg: 100 }), [], EMPTY_DECLARED));
    expect(outcome.ok && outcome.limits.axes.accel_mps2).toEqual({ value: 0.5, source: { kind: 'gross_mass' } });
  });

  it('answers the kernel refusal instead of throwing', () => {
    const outcome = computeDriveLimits(robotInputOf(model({ drive_profile: { speed_mps: -1 } })), loadInputOf(payload({}), [], EMPTY_DECLARED));
    expect(outcome.ok).toBe(false);
  });
});
