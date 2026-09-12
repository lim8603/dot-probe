import type { TFunction } from 'i18next';
import { type components } from '../../api/types';

export type EquipmentPort = components['schemas']['EquipmentPort'];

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

/** `Equipment.ports` 를 목록으로 — 서버가 `EquipmentPort[]` 로 주지만 열린 JSON 이라 방어한다. */
export function portsOf(raw: unknown): EquipmentPort[] {
  if (!Array.isArray(raw)) return [];
  return raw.filter((p): p is EquipmentPort => typeof p === 'object' && p !== null && typeof (p as EquipmentPort).id === 'string');
}
