/**
 * 링크 한 줄의 그리기 기하 — 디자인 4차 질문 B 답(ADR-072 · 링크 = 방향 하나).
 *
 * 반대 방향 짝이 있는 링크만 진행 방향 **오른쪽**으로 비켜 긋는다(도로의 차선과 같은 관용이라
 * 범례가 필요 없다). 짝이 없으면 노드 중심을 그대로 잇는다. 화살촉은 도착 끝 가까이에 두되
 * 노드 마커에 가리지 않을 만큼 물러선다. 비킴 · 물러섬은 **화면 px** 이라 해상도를 곱해 지도
 * 단위로 바꾼다 — 확대해도 차선 폭이 같다.
 */

/** 짝 링크가 비켜 서는 거리(px). */
export const PAIR_OFFSET_PX = 5;
/** 화살촉이 도착 끝에서 물러서는 거리(px). */
export const ARROW_BACK_PX = 12;

export interface LinkDrawing {
  line: [[number, number], [number, number]];
  arrow: [number, number];
  /** 좌표 각도(반시계, 라디안) — from → to. */
  angle: number;
}

export function linkDrawing(
  from: [number, number],
  to: [number, number],
  paired: boolean,
  resolution: number,
): LinkDrawing {
  const [x1, y1] = from;
  const [x2, y2] = to;
  const dx = x2 - x1;
  const dy = y2 - y1;
  const len = Math.hypot(dx, dy);
  const ux = len > 0 ? dx / len : 0;
  const uy = len > 0 ? dy / len : 0;
  const shift = paired ? PAIR_OFFSET_PX * resolution : 0;
  // 오른쪽 법선 = 진행 방향을 시계로 90° 돌린 것 — (uy, -ux) (지도 y 는 위로 는다).
  const ox = uy * shift;
  const oy = -ux * shift;
  const back = Math.min(ARROW_BACK_PX * resolution, len / 2);
  return {
    line: [
      [x1 + ox, y1 + oy],
      [x2 + ox, y2 + oy],
    ],
    arrow: [x2 + ox - ux * back, y2 + oy - uy * back],
    angle: Math.atan2(dy, dx),
  };
}
