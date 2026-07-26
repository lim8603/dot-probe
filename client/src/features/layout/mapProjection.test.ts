import { describe, expect, it } from 'vitest';

import { fitResolution, paddedExtent, pyramidResolutions } from './mapProjection';

/**
 * 초기 뷰 계산 (#110).
 *
 * 여기서 지키는 것은 "**현장 전체가 화면에 들어온다**" 하나다. 이게 깨졌을 때
 * 증상은 조용하다 — 지도는 멀쩡히 그려지고 로봇 피처도 소스에 있는데, 원점
 * 근처의 로봇만 화면 밖에 남아 관제가 빈 현장처럼 보였다.
 */
describe('fitResolution', () => {
  const extent = [0, 0, 10, 6];

  it('현장 전체가 담기는 계단을 고른다 — 잘리는 쪽으로 반올림하지 않는다', () => {
    const size = [834, 675];
    const resolution = fitResolution(extent, size);
    // 담긴다 = 두 축 모두 뷰포트 안.
    expect((extent[2] - extent[0]) / resolution).toBeLessThanOrEqual(size[0]);
    expect((extent[3] - extent[1]) / resolution).toBeLessThanOrEqual(size[1]);
  });

  it('고른 값은 피라미드 계단 위에 있다 — 뷰가 계단 밖으로 나가면 스냅으로 되돌아간다', () => {
    const resolution = fitResolution(extent, [834, 675]);
    expect(pyramidResolutions(extent)).toContain(resolution);
  });

  it('담기는 계단 중 가장 확대된 것을 고른다', () => {
    const size = [834, 675];
    const resolution = fitResolution(extent, size);
    const steps = pyramidResolutions(extent);
    const tighter = steps.filter((r) => r < resolution);
    // 한 계단 더 확대하면 반드시 잘려야 한다(= 지금이 최대 확대).
    for (const step of tighter) {
      const fits =
        (extent[2] - extent[0]) / step <= size[0] && (extent[3] - extent[1]) / step <= size[1];
      expect(fits).toBe(false);
    }
  });

  it('뷰포트가 타일 한 변보다 좁으면 계단이 없어도 담기는 값을 준다', () => {
    const size = [80, 60];
    const resolution = fitResolution(extent, size);
    expect((extent[2] - extent[0]) / resolution).toBeLessThanOrEqual(size[0]);
  });
});

describe('paddedExtent', () => {
  it('경계 위의 대상이 잘리지 않게 여백을 둔다', () => {
    const padded = paddedExtent([0, 0, 10, 6]);
    expect(padded[0]).toBeLessThan(0);
    expect(padded[1]).toBeLessThan(0);
    expect(padded[2]).toBeGreaterThan(10);
    expect(padded[3]).toBeGreaterThan(6);
  });

  it('여백은 긴 변 기준이라 가로세로가 같은 크기로 늘어난다', () => {
    const [minX, minY, maxX, maxY] = paddedExtent([0, 0, 10, 6], 0.1);
    expect(maxX - 10).toBeCloseTo(-minX);
    expect(maxY - 6).toBeCloseTo(-minY);
    expect(-minX).toBeCloseTo(1);
  });
});
