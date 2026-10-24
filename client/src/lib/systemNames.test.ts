import { describe, expect, it } from 'vitest';
import i18n from '../i18n';
import { systemName, systemStageName } from './systemNames';

type SolutionT = Parameters<typeof systemName>[0];
const tOf = (lng: string) => i18n.getFixedT(lng, 'solution') as unknown as SolutionT;

describe('systemName', () => {
  it('shows a seeded row in the viewer language and a row people made as they wrote it', () => {
    expect(systemName(tOf('ko'), 'Probe standard transfer RF', true)).toBe('프로브 표준 이재 RF');
    expect(systemName(tOf('en'), 'Probe standard transfer RF', true)).toBe('Probe standard transfer RF');
    expect(systemName(tOf('ko'), 'Probe standard transfer RF', false)).toBe('Probe standard transfer RF');
    expect(systemName(tOf('ko'), 'A row no locale knows', true)).toBe('A row no locale knows');
    expect(systemStageName(tOf('zh'), 'Pass', true)).toBe('通过');
    expect(systemStageName(tOf('ko'), 'Pass', false)).toBe('Pass');
  });
});
