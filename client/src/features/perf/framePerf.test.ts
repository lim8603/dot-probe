import { describe, expect, it } from 'vitest';
import { emptyBucket, perfEnabled, rollUp, stat } from './framePerf';

describe('stat', () => {
  it('is null for no samples', () => {
    expect(stat([])).toBeNull();
  });

  it('takes nearest-rank percentiles from unsorted samples', () => {
    const samples = [5, 1, 4, 2, 3, 10, 9, 8, 7, 6];
    expect(stat(samples)).toEqual({ n: 10, p50: 5, p95: 10, max: 10, sum: 55 });
  });

  it('gives one sample as every percentile', () => {
    expect(stat([16.66])).toEqual({ n: 1, p50: 16.7, p95: 16.7, max: 16.7, sum: 16.7 });
  });
});

describe('rollUp', () => {
  it('counts animation frames as fps and slow frames past 50 ms', () => {
    const b = emptyBucket();
    b.frames.push(16, 17, 16, 120, 51);
    const row = rollUp(3, 1_000, b, null);
    expect(row.fps).toBe(5);
    expect(row.slowFrames).toBe(2);
    expect(row.frame?.max).toBe(120);
  });

  it('sums stream bytes into KB and keeps the last robot count', () => {
    const b = emptyBucket();
    b.wsBytes.push(1024, 2048);
    b.robots = 50;
    const row = rollUp(0, 0, b, 12.5);
    expect(row.wsFrames).toBe(2);
    expect(row.wsKb).toBe(3);
    expect(row.robots).toBe(50);
    expect(row.heapMb).toBe(12.5);
    expect(row.parse).toBeNull();
  });
});

describe('perfEnabled', () => {
  it('is off without the URL flag', () => {
    expect(perfEnabled).toBe(false);
  });
});
