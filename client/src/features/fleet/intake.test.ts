import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import { HOLDS, INTAKE_ITEMS, ROBOT_REASONS, intakeView } from './intake';

const rowOf = (view: ReturnType<typeof intakeView>, item: string) => view.rows.find((r) => r.item === item)!;

describe('intakeView', () => {
  it('puts what the fleet itself holds the robot to on rows of its own, ahead of the items', () => {
    const view = intakeView({
      refused: ['circuit_breaker', 'fleet_move:park'],
      missing_capabilities: [],
      not_judged: [],
      contract_version: 7,
    });
    expect(view.headline).toBe('refused');
    expect(view.rows.slice(0, 2)).toMatchObject([
      { item: 'hold', state: 'unmet', reason: 'circuit_breaker' },
      { item: 'hold', state: 'unmet', reason: 'fleet_move_park' },
    ]);
    expect(view.rows.slice(2).map((r) => r.item)).toEqual([...INTAKE_ITEMS]);
    expect(view.unknown).toEqual([]);
  });

  it('keeps a fleet move of a kind it does not know as it came', () => {
    const view = intakeView({ refused: ['fleet_move:dance'], missing_capabilities: [], not_judged: [], contract_version: 7 });
    expect(view.unknown).toEqual(['fleet_move:dance']);
  });

  it('reads a robot nothing holds back as meeting every item', () => {
    const view = intakeView({ refused: [], missing_capabilities: [], not_judged: [], contract_version: 7 });
    expect(view.headline).toBe('met');
    expect(view.rows.map((r) => r.item)).toEqual([...INTAKE_ITEMS]);
    expect(view.rows.every((r) => r.state === 'met')).toBe(true);
    expect(view.unknown).toEqual([]);
  });

  it('puts the robot state reason on the robot row and each fleet finding on its own row', () => {
    const view = intakeView({
      refused: ['alarm:motor_overheat', 'layout_mismatch', 'clock_off'],
      missing_capabilities: [],
      not_judged: [],
      contract_version: 7,
    });
    expect(view.headline).toBe('refused');
    expect(rowOf(view, 'robot')).toMatchObject({ state: 'unmet', reason: 'alarm', alarmCode: 'motor_overheat' });
    expect(rowOf(view, 'layout').state).toBe('unmet');
    expect(rowOf(view, 'clock').state).toBe('unmet');
    expect(rowOf(view, 'payload').state).toBe('met');
    expect(rowOf(view, 'contract').state).toBe('met');
  });

  it('draws as not judged exactly the items the fleet lists, whatever the contract version', () => {
    const view = intakeView({
      refused: ['payload_mismatch'],
      missing_capabilities: [],
      not_judged: ['contract', 'capabilities'],
      contract_version: null,
    });
    expect(rowOf(view, 'contract').state).toBe('notJudged');
    expect(rowOf(view, 'capabilities').state).toBe('notJudged');
    expect(rowOf(view, 'payload').state).toBe('unmet');
    expect(rowOf(view, 'layout').state).toBe('met');

    // An announced robot whose clock and payload the fleet has no input for is not met on them.
    const working = intakeView({ refused: [], missing_capabilities: [], not_judged: ['clock', 'payload'], contract_version: 7 });
    expect(rowOf(working, 'clock').state).toBe('notJudged');
    expect(rowOf(working, 'payload').state).toBe('notJudged');
    expect(rowOf(working, 'contract').state).toBe('met');

    // No announcement but nothing listed: the version alone does not make an item not judged.
    const silent = intakeView({ refused: [], missing_capabilities: [], not_judged: [], contract_version: null });
    expect(silent.rows.every((r) => r.state === 'met')).toBe(true);
  });

  it('lets a finding win over not judged on the same item', () => {
    const view = intakeView({
      refused: ['layout_mismatch'],
      missing_capabilities: ['lift'],
      not_judged: ['layout', 'capabilities'],
      contract_version: 7,
    });
    expect(rowOf(view, 'layout')).toMatchObject({ state: 'unmet', reason: 'layout_mismatch' });
    expect(rowOf(view, 'capabilities')).toMatchObject({ state: 'unmet', capabilities: ['lift'] });
  });

  it('does not call a robot with items not judged all met, and says when nothing is judged yet', () => {
    const some = intakeView({ refused: [], missing_capabilities: [], not_judged: ['payload'], contract_version: 7 });
    expect(some.headline).toBe('unjudged');
    expect(some.nothingJudged).toBe(false);
    const none = intakeView({
      refused: [],
      missing_capabilities: [],
      not_judged: ['contract', 'layout', 'clock', 'payload', 'capabilities'],
      contract_version: null,
    });
    expect(none.headline).toBe('unjudged');
    expect(none.nothingJudged).toBe(true);
    // A refusal still leads the header.
    const held = intakeView({ refused: ['silent'], missing_capabilities: [], not_judged: ['payload'], contract_version: 7 });
    expect(held.headline).toBe('refused');
  });

  it('does not confirm an item met on a frame from before the fleet listed what it did not judge', () => {
    const old = (refused: string[], missing: string[]) =>
      intakeView({ refused, missing_capabilities: missing, contract_version: 7 } as unknown as Parameters<
        typeof intakeView
      >[0]);
    const clear = old([], []);
    expect(clear.headline).toBe('unconfirmed');
    expect(clear.unconfirmed).toBe('oldFleet');
    // The robot's own state is always judged; every other item may have been skipped unsaid.
    expect(rowOf(clear, 'robot').state).toBe('met');
    for (const item of ['contract', 'layout', 'clock', 'payload', 'capabilities']) {
      expect(rowOf(clear, item).state, item).toBe('unconfirmed');
    }
    expect(clear.nothingJudged).toBe(false);
    // A finding still stands on its row, and a refusal or missing capability still leads the header.
    const held = old(['layout_mismatch'], ['lift']);
    expect(held.headline).toBe('refused');
    expect(rowOf(held, 'layout').state).toBe('unmet');
    expect(rowOf(held, 'capabilities').state).toBe('unmet');
    expect(rowOf(held, 'clock').state).toBe('unconfirmed');
    expect(old([], ['lift']).headline).toBe('partial');
    // An empty list on a newer frame is a judgement of every item.
    const judged = intakeView({ refused: [], missing_capabilities: [], not_judged: [], contract_version: 7 });
    expect(judged.unconfirmed).toBeNull();
  });

  it('keeps the robot in work when only fitted capabilities are missing, naming them', () => {
    const view = intakeView({
      refused: [],
      missing_capabilities: ['lift', 'clamp'],
      not_judged: [],
      contract_version: 7,
    });
    expect(view.headline).toBe('partial');
    expect(rowOf(view, 'capabilities')).toMatchObject({ state: 'unmet', capabilities: ['lift', 'clamp'] });
  });

  it('reads a robot that says it does not know where it is as held on its state', () => {
    const view = intakeView({ refused: ['not_localized'], missing_capabilities: [], not_judged: [], contract_version: 7 });
    expect(view.headline).toBe('refused');
    expect(rowOf(view, 'robot')).toMatchObject({ state: 'unmet', reason: 'not_localized' });
    expect(view.unknown).toEqual([]);
  });

  it('shows a reason this build does not know rather than dropping it, and counts it as a refusal', () => {
    const view = intakeView({ refused: ['battery_low'], missing_capabilities: [], not_judged: [], contract_version: 7 });
    expect(view.headline).toBe('refused');
    expect(view.unknown).toEqual(['battery_low']);
  });

  it('confirms no item met beside a reason this build cannot place, as it may belong to any of them', () => {
    const view = intakeView({
      refused: ['battery_low', 'layout_mismatch'],
      missing_capabilities: [],
      not_judged: ['payload'],
      contract_version: 7,
    });
    expect(view.unconfirmed).toBe('unknownReason');
    expect(rowOf(view, 'robot').state).toBe('unconfirmed');
    expect(rowOf(view, 'clock').state).toBe('unconfirmed');
    expect(rowOf(view, 'contract').state).toBe('unconfirmed');
    // What the fleet did say stands: a finding stays unmet and an item it did not judge stays so.
    expect(rowOf(view, 'layout').state).toBe('unmet');
    expect(rowOf(view, 'payload').state).toBe('notJudged');
    expect(view.rows.some((r) => r.state === 'met')).toBe(false);
  });
});

describe('intake words', () => {
  it('has every item, state, headline and reason in every language', () => {
    for (const lng of ['ko', 'en', 'zh']) {
      const t = i18n.getFixedT(lng, 'fleet') as unknown as (key: string, options?: object) => string;
      const keys = [
        'intake.title',
        'intake.unknownReason',
        'intake.capabilitiesMissing',
        'intake.nothingJudged',
        'intake.unconfirmedWhy.oldFleet',
        'intake.unconfirmedWhy.unknownReason',
        ...['met', 'refused', 'partial', 'unjudged', 'unconfirmed'].map((h) => `intake.headline.${h}`),
        ...['contract', 'layout', 'clock', 'payload', 'capabilities'].map((item) => `intake.notJudgedWhy.${item}`),
        ...['met', 'unmet', 'notJudged', 'unconfirmed'].map((s) => `intake.state.${s}`),
        ...INTAKE_ITEMS.map((item) => `intake.item.${item}`),
        'intake.state.held',
        ...Object.values(HOLDS).map((r) => `intake.reason.${r}`),
        ...ROBOT_REASONS.map((r) => `intake.reason.${r}`),
        ...['contract_unsupported', 'layout_mismatch', 'clock_off', 'payload_mismatch'].map((r) => `intake.reason.${r}`),
      ];
      for (const key of keys) expect(t(key, { list: 'x', version: 7 }), `${lng} ${key}`).not.toContain('intake.');
    }
  });
});
