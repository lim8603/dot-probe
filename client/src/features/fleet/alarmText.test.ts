import { describe, expect, it } from 'vitest';

import i18n from '../../i18n';
import en from '../../locales/en/fleet.json';
import ko from '../../locales/ko/fleet.json';
import zh from '../../locales/zh/fleet.json';
import { alarmSentence, eventDetail } from './alarmText';

type FleetT = Parameters<typeof alarmSentence>[0];
const tOf = (lng: string) => i18n.getFixedT(lng, 'fleet') as unknown as FleetT;

describe('alarmSentence', () => {
  const offGraph = { distance: '3.2', tolerance: '1.5', nearest: 'N-C3' };

  it('words an alarm in the viewer’s language from its code and values', () => {
    expect(alarmSentence(tOf('ko'), 'off_graph', offGraph, 'server text')).toContain('경로망에서 3.2 m');
    expect(alarmSentence(tOf('en'), 'off_graph', offGraph, 'server text')).toContain('3.2 m off the route network');
  });

  it('picks the worded variant a value names', () => {
    expect(
      alarmSentence(tOf('ko'), 'order_payload_held', { order: 'W-1', variant: 'restart_suspect' }, 'x'),
    ).toContain('직전 관제 실행들');
    expect(alarmSentence(tOf('ko'), 'order_payload_held', { order: 'W-1' }, 'x')).toContain('운반물을 실었을');
  });

  it('shows a robot’s own alarm as written', () => {
    expect(alarmSentence(tOf('ko'), 'motor_overheat', {}, 'Motor 2 over 90 C')).toBe('Motor 2 over 90 C');
  });

  it('leaves a non-alarm event’s detail alone', () => {
    expect(eventDetail(tOf('ko'), { detail: 'zone A' })).toBe('zone A');
  });

  it('has the same alarm sentences in every language', () => {
    const keys = (m: Record<string, string>) => Object.keys(m).sort();
    expect(keys(en.alarm.message)).toEqual(keys(ko.alarm.message));
    expect(keys(zh.alarm.message)).toEqual(keys(ko.alarm.message));
  });
});
