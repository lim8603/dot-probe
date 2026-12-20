import { describe, expect, it } from 'vitest';

import { askFleet, askFleetTogether, FleetRequestError } from './fleetRest';

const MAIN = 'ws://main:8081/ws';
const BACKUP = 'ws://backup:8081/ws';

/** An ask that answers per HTTP base from `answers`, throwing what an answer holds as an error. */
function asker(answers: Record<string, string | Error>) {
  const asked: string[] = [];
  const ask = (base: string) => {
    asked.push(base);
    const answer = answers[base];
    return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer);
  };
  return { ask, asked };
}

describe('askFleet', () => {
  it('takes the main when it answers and does not ask the backup', async () => {
    const { ask, asked } = asker({ 'http://main:8081': 'main', 'http://backup:8081': 'backup' });
    await expect(askFleet([MAIN, BACKUP], ask)).resolves.toEqual({ value: 'main', base: 'http://main:8081' });
    expect(asked).toEqual(['http://main:8081']);
  });

  it('passes to the backup when the main cannot be reached or answers 5xx', async () => {
    for (const failure of [new TypeError('Failed to fetch'), new FleetRequestError('down', 502)]) {
      const { ask } = asker({ 'http://main:8081': failure, 'http://backup:8081': 'backup' });
      await expect(askFleet([MAIN, BACKUP], ask)).resolves.toEqual({ value: 'backup', base: 'http://backup:8081' });
    }
  });

  it('stops at a refusal that is not the fleet failing', async () => {
    const refused = new FleetRequestError('forbidden', 403);
    const { ask, asked } = asker({ 'http://main:8081': refused, 'http://backup:8081': 'backup' });
    await expect(askFleet([MAIN, BACKUP], ask)).rejects.toBe(refused);
    expect(asked).toEqual(['http://main:8081']);
  });

  it('stops at an abort', async () => {
    const abort = new DOMException('aborted', 'AbortError');
    const { ask, asked } = asker({ 'http://main:8081': abort, 'http://backup:8081': 'backup' });
    await expect(askFleet([MAIN, BACKUP], ask)).rejects.toBe(abort);
    expect(asked).toEqual(['http://main:8081']);
  });

  it('prefers an answer that is ours, else returns the first one that is not', async () => {
    const { ask } = asker({ 'http://main:8081': 'other', 'http://backup:8081': 'ours' });
    await expect(askFleet([MAIN, BACKUP], ask, (v) => v === 'ours')).resolves.toEqual({
      value: 'ours',
      base: 'http://backup:8081',
    });
    await expect(askFleet([MAIN, BACKUP], ask, () => false)).resolves.toEqual({
      value: 'other',
      base: 'http://main:8081',
    });
  });

  it('throws a failure a fleet answered with over an unreachable address', async () => {
    const ledgerOff = new FleetRequestError('the order ledger is not reached', 503);
    const { ask } = asker({ 'http://main:8081': new TypeError('Failed to fetch'), 'http://backup:8081': ledgerOff });
    await expect(askFleet([MAIN, BACKUP], ask)).rejects.toBe(ledgerOff);
  });
});

describe('askFleetTogether', () => {
  it('asks every address and prefers the main when both answer', async () => {
    const { ask, asked } = asker({ 'http://main:8081': 'main', 'http://backup:8081': 'backup' });
    await expect(askFleetTogether([MAIN, BACKUP], ask)).resolves.toEqual({ value: 'main', base: 'http://main:8081' });
    expect(asked).toEqual(['http://main:8081', 'http://backup:8081']);
  });

  it('takes the backup when the main fails, whatever the failure', async () => {
    for (const failure of [
      new TypeError('Failed to fetch'),
      new FleetRequestError('forbidden', 403),
      new DOMException('aborted', 'AbortError'),
    ]) {
      const { ask } = asker({ 'http://main:8081': failure, 'http://backup:8081': 'backup' });
      await expect(askFleetTogether([MAIN, BACKUP], ask)).resolves.toEqual({
        value: 'backup',
        base: 'http://backup:8081',
      });
    }
  });

  it('asks the backup while the main has not settled yet', async () => {
    const asked: string[] = [];
    let failMain: (error: Error) => void = () => {};
    const ask = (base: string) => {
      asked.push(base);
      return base === 'http://main:8081'
        ? new Promise<string>((_, reject) => (failMain = reject))
        : Promise.resolve('backup');
    };
    const answer = askFleetTogether([MAIN, BACKUP], ask);
    expect(asked).toEqual(['http://main:8081', 'http://backup:8081']);
    // A main that hangs ends at the caller's deadline; then the backup's answer stands.
    failMain(new DOMException('deadline', 'AbortError'));
    await expect(answer).resolves.toEqual({ value: 'backup', base: 'http://backup:8081' });
  });

  it('prefers an answer `preferred` accepts at any address, else the first answer', async () => {
    const { ask } = asker({ 'http://main:8081': 'standby', 'http://backup:8081': 'serving' });
    await expect(askFleetTogether([MAIN, BACKUP], ask, (v) => v !== 'standby')).resolves.toEqual({
      value: 'serving',
      base: 'http://backup:8081',
    });
    await expect(askFleetTogether([MAIN, BACKUP], ask, () => false)).resolves.toEqual({
      value: 'standby',
      base: 'http://main:8081',
    });
  });

  it('throws the main failure when no address answers', async () => {
    const down = new TypeError('Failed to fetch');
    const { ask } = asker({ 'http://main:8081': down, 'http://backup:8081': new FleetRequestError('x', 502) });
    await expect(askFleetTogether([MAIN, BACKUP], ask)).rejects.toBe(down);
  });
});
