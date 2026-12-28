import { describe, expect, it } from 'vitest';
import { matchingRobots } from './robotSearch';

const roster = ['AMR-10', 'AMR-100', 'AMR-001', 'LIFT-1'].map((serialNumber) => ({ serialNumber }));
const found = (query: string) => matchingRobots(roster, query).map((r) => r.serialNumber);

describe('matchingRobots', () => {
  it('keeps the roster for a blank query', () => {
    expect(found('  ')).toEqual(['AMR-10', 'AMR-100', 'AMR-001', 'LIFT-1']);
  });

  it('finds a part of a serial whatever the case', () => {
    expect(found('lift')).toEqual(['LIFT-1']);
    expect(found('00')).toEqual(['AMR-100', 'AMR-001']);
  });

  it('puts the serial typed in full first', () => {
    const shorter = matchingRobots([{ serialNumber: 'AMR-100' }, { serialNumber: 'AMR-10' }], 'amr-10');
    expect(shorter.map((r) => r.serialNumber)).toEqual(['AMR-10', 'AMR-100']);
  });

  it('finds a robot by a further word, such as a version it runs', () => {
    const versions: Record<string, string[]> = { 'AMR-10': ['1.4.2'], 'AMR-001': ['1.5.0'] };
    const byVersion = matchingRobots(roster, '1.4', (r) => versions[r.serialNumber] ?? []);
    expect(byVersion.map((r) => r.serialNumber)).toEqual(['AMR-10']);
  });
});
