import { describe, expect, it } from 'vitest';
import { EMPTY_SCAN, readScan } from './agentScan';

describe('readScan', () => {
  it('leaves every empty field to the server', () => {
    expect(readScan(EMPTY_SCAN)).toEqual({
      request: {},
      badTarget: null,
      badPort: false,
      badWindow: false,
      tuned: 0,
    });
  });

  it('takes addresses parted by commas, semicolons, spaces or lines', () => {
    const { request } = readScan({ ...EMPTY_SCAN, targets: ' 10.20.4.12, 10.20.5.255;10.20.6.1\n10.20.7.1 ' });
    expect(request).toEqual({ targets: ['10.20.4.12', '10.20.5.255', '10.20.6.1', '10.20.7.1'] });
  });

  it.each(['robot-01', '10.20.4.0/24', '10.20.4', '10.20.4.256', '10.20.4.012', 'fe80::1', '10.20.4.12:27411'])(
    'names %s as the entry the server would refuse',
    (entry) => {
      const reading = readScan({ ...EMPTY_SCAN, targets: `10.20.4.12, ${entry}` });
      expect(reading.badTarget).toBe(entry);
      expect(reading.request).toBeNull();
    },
  );

  it('sends the wait in milliseconds, and the port and the mDNS choice as set', () => {
    const reading = readScan({ targets: '', port: '27500', windowSecs: '2.5', mdns: 'off' });
    expect(reading.request).toEqual({ port: 27500, window_ms: 2500, mdns: false });
    expect(reading.tuned).toBe(3);
    expect(readScan({ ...EMPTY_SCAN, mdns: 'on' }).request).toEqual({ mdns: true });
  });

  it.each(['0', '65536', '1.5', 'x'])('refuses the port %s', (port) => {
    expect(readScan({ ...EMPTY_SCAN, port })).toMatchObject({ badPort: true, request: null });
  });

  it.each(['0', '31', '-1', 'x'])('refuses a wait of %s seconds', (windowSecs) => {
    expect(readScan({ ...EMPTY_SCAN, windowSecs })).toMatchObject({ badWindow: true, request: null });
  });
});
