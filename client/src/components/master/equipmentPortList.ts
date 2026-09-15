import type { TFunction } from 'i18next';
import { type components } from '../../api/types';

export type EquipmentPort = components['schemas']['EquipmentPort'];
export type PortOffset = components['schemas']['PortOffset'];
export type PortProtocol = components['schemas']['PortProtocol'];

/**
 * 짐이 포트를 지나는 쪽 — probe-world `PortDirection` 의 와이어 표기 그대로
 * (`PortDirection::as_wire`). **개체가 드는 값**이다(ADR-066 Amendment 4 결정 20):
 * 규약의 방향과 한 축이라 배치가 따로 들면 둘이 갈린다. 편집기도 이 어휘를 읽는다
 * (`overlayTypes` 가 재수출) — 낱말이 한 벌이어야 저장한 방향을 IR 이 읽는다.
 */
export const PORT_DIRECTIONS = ['In', 'Out', 'Both'] as const;

export type PortDirection = (typeof PORT_DIRECTIONS)[number];

export function isPortDirection(value: unknown): value is PortDirection {
  return typeof value === 'string' && (PORT_DIRECTIONS as readonly string[]).includes(value);
}

/** 없으면 `Both` — 캐노니컬 기본과 같다(서버도 빈 값을 양방향으로 읽는다). */
export function directionOf(value: unknown): PortDirection {
  return isPortDirection(value) ? value : 'Both';
}

/**
 * 세 축이 다 정수일 때만 오프셋이다(mm). 하나라도 빠지면 「재본 적 없음」이고,
 * `0, 0, 0` 은 설비 원점 그 자리를 가리키는 실측값이다.
 */
export function offsetOf(raw: unknown): PortOffset | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const o = raw as Record<string, unknown>;
  const ints = [o.x, o.y, o.z].map((v) => (typeof v === 'number' && Number.isFinite(v) ? Math.trunc(v) : null));
  if (ints.some((v) => v === null)) return null;
  return { x: ints[0] as number, y: ints[1] as number, z: ints[2] as number };
}

/** 「250, 0, 1200 mm」 — 표 · 읽기 행 · 툴팁이 같은 글자를 쓴다. */
export function formatOffset(offset: PortOffset | null | undefined): string | null {
  return offset ? `${offset.x}, ${offset.y}, ${offset.z} mm` : null;
}

/** 안 쓰는 키 중 첫 것 — `A1`, `A2`, … (디자인 #194 답 C: 새 키는 안 쓰는 순서로). */
export function nextPortKey(ports: EquipmentPort[]): string {
  const used = new Set(ports.map((p) => p.id));
  for (let i = 1; ; i += 1) {
    const key = `A${i}`;
    if (!used.has(key)) return key;
  }
}

/** 「n포트 · 비활성 m」 — 개체 표의 포트 열과 포트 절 머리가 같은 글자를 쓴다. */
export function summarizePorts(ports: EquipmentPort[], t: TFunction<'solution'>): string {
  if (ports.length === 0) return t('equipments.instances.ports.none');
  const off = ports.filter((p) => p.enabled === false).length;
  const head = t('equipments.instances.ports.count', { count: ports.length });
  return off > 0 ? `${head} · ${t('equipments.instances.ports.disabledCount', { count: off })}` : head;
}

/** 규약 한 단계의 타임아웃 — 기본값(규약)과 이 포트가 정한 값(없으면 기본을 따른다). */
export interface StageTimeout {
  index: number;
  name: string;
  base: number;
  current: number | undefined;
}

/**
 * 단계마다 타임아웃 한 줄 — 설비 쪽 편집 조각과 편집기 읽기 행이 같은 줄을 쓴다(디자인 4차
 * M5). `overrides` 는 계약 `timeout_overrides` 이고 화면 낱말은 「타임아웃」 · 「기본」 · 「설정」이다.
 */
export function stageTimeouts(
  stages: ReadonlyArray<{ name: string; timeout_s: number }>,
  overrides: Record<string, number> | null | undefined,
): StageTimeout[] {
  return stages.map((stage, index) => ({
    index,
    name: stage.name,
    base: stage.timeout_s,
    current: overrides?.[String(index)],
  }));
}

/** `Equipment.ports` 를 목록으로 — 서버가 `EquipmentPort[]` 로 주지만 열린 JSON 이라 방어한다. */
export function portsOf(raw: unknown): EquipmentPort[] {
  if (!Array.isArray(raw)) return [];
  return raw.filter((p): p is EquipmentPort => typeof p === 'object' && p !== null && typeof (p as EquipmentPort).id === 'string');
}
