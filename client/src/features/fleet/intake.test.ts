import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import { INTAKE_ITEMS, ROBOT_REASONS, intakeView } from './intake';

const rowOf = (view: ReturnType<typeof intakeView>, item: string) => view.rows.find((r) => r.item === item)!;

describe('intakeView', () => {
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

  it('does not judge the contract or the fitted capabilities of a robot that announced nothing', () => {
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

  it('shows a reason this build does not know rather than dropping it, and counts it as a refusal', () => {
    const view = intakeView({ refused: ['battery_low'], missing_capabilities: [], not_judged: [], contract_version: 7 });
    expect(view.headline).toBe('refused');
    expect(view.unknown).toEqual(['battery_low']);
    expect(view.rows.every((r) => r.state === 'met')).toBe(true);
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
        ...['met', 'refused', 'partial'].map((h) => `intake.headline.${h}`),
        ...['met', 'unmet', 'notJudged'].map((s) => `intake.state.${s}`),
        ...INTAKE_ITEMS.map((item) => `intake.item.${item}`),
        ...ROBOT_REASONS.map((r) => `intake.reason.${r}`),
        ...['contract_unsupported', 'layout_mismatch', 'clock_off', 'payload_mismatch'].map((r) => `intake.reason.${r}`),
      ];
      for (const key of keys) expect(t(key, { list: 'x', version: 7 }), `${lng} ${key}`).not.toContain('intake.');
    }
  });
});
