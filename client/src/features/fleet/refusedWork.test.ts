import { describe, expect, it } from 'vitest';
import equipmentSource from '../../../../ports/probe-fleet-interface/src/equipment.rs?raw';

import i18n from '../../i18n';
import { withoutComments } from '../../locales/rustSource';
import type { HeldMission } from './heldApi';
import { REFUSALS, awaitsIdInDock, refusedWhy, saysPlaceFirst } from './refusedWork';

const row = (over: Partial<HeldMission>) => ({ resumable: false, stopped_step_done: false, ...over }) as HeldMission;

/** The words of `name` in the contract's `dock_refusal`. */
function contractWords(name: string): string | undefined {
  const source = withoutComments(equipmentSource);
  const body = source.slice(source.indexOf('pub mod dock_refusal'));
  return new RegExp(`pub const ${name}: &str\\s*=\\s*"([^"]*)";`).exec(body)?.[1];
}

describe('work a robot refused', () => {
  it('knows the refusals by the very words of the contract', () => {
    for (const [key, words] of Object.entries(REFUSALS)) {
      expect(words, key).toBe(contractWords(key.toUpperCase()));
    }
  });

  it('says why in every language, and shows words it does not know as they came', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const t = i18n.getFixedT(lng, 'fleet');
      const said = Object.values(REFUSALS).map((refused_reason) => refusedWhy(t, row({ refused_reason })));
      expect(new Set(said).size, lng).toBe(Object.keys(REFUSALS).length);
      expect(said.filter((why) => !why || why.startsWith('held.') || why.startsWith('equipment:')), lng).toEqual([]);
      expect(refusedWhy(t, row({ refused_reason: 'battery: too low' }))).toBe('battery: too low');
      expect(refusedWhy(t, row({}))).toBeNull();
    }
  });

  it('has the place of the payload said before the reset only while the robot stands in the dock', () => {
    const docked = { refused_reason: REFUSALS.payload_between, stopped_in: 'pick' };
    expect(saysPlaceFirst(row(docked))).toBe(true);
    // After a step taken for done, whatever the robot gives as its reason.
    expect(saysPlaceFirst(row({ ...docked, refused_reason: 'battery: too low', stopped_step_done: true }))).toBe(true);
    expect(saysPlaceFirst(row({ ...docked, refused_reason: REFUSALS.already_carrying }))).toBe(false);
    // A drop taken for done is named out of the dock as well, where another reason says nothing of it.
    expect(saysPlaceFirst(row({ ...docked, stopped_in: 'drop', stopped_step_done: true }))).toBe(true);
    expect(
      saysPlaceFirst(row({ stopped_in: 'drop', stopped_step_done: true, refused_reason: 'battery: too low' })),
    ).toBe(false);
    // Its own device or fork keeps it there, whatever is said of the payload.
    for (const refused_reason of [REFUSALS.device_moves, REFUSALS.lift_between]) {
      expect(saysPlaceFirst(row({ ...docked, refused_reason }))).toBe(false);
      expect(saysPlaceFirst(row({ ...docked, refused_reason, stopped_step_done: true }))).toBe(false);
    }
    // Not stopped any more, or with no step whose payload could be placed.
    expect(saysPlaceFirst(row({ ...docked, resumable: true }))).toBe(false);
    expect(saysPlaceFirst(row({ ...docked, stopped_in: null }))).toBe(false);
    expect(saysPlaceFirst(row({ stopped_in: 'pick', stopped_step_done: true }))).toBe(false);
  });

  it('tells a payload to be identified in the dock from one carried to a wait node', () => {
    const unread = { waits_for: 'payload_id', cause: 'payload_unread' };
    expect(awaitsIdInDock(row({ ...unread, stopped_in: 'pick', stopped_step_done: true }))).toBe(true);
    expect(awaitsIdInDock(row({ ...unread, stopped_in: null }))).toBe(false);
    expect(awaitsIdInDock(row({ ...unread, stopped_in: 'drop', stopped_step_done: true }))).toBe(false);
    expect(awaitsIdInDock(row({ stopped_in: 'pick', stopped_step_done: true }))).toBe(false);
  });
});
