/**
 * 능력 목록(문자열 Chip) 공용 헬퍼 — 로봇 모델/인스턴스가 공유한다
 * (TASK-058D 리뷰: 뷰마다 복붙되던 `asStringArray` 추출).
 *
 * 서버의 `capabilities` / `capabilities_override` 는 `Value`(JSONB)라 폼이
 * 다루는 문자열 말고 다른 형태가 들어 있을 수 있다. 폼은 문자열만 편집하되,
 * **저장 시 비문자열 항목은 원본 그대로 보존**한다 — 이름만 고친 저장이
 * 구조화된 능력 데이터를 지우는 손상을 막는다(058C "미등록 타입 강제 변환
 * 제거"와 동일 원칙).
 */

import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { normalizeChips } from '../../components/chips';

type CapabilityEntry = { id: string; robot: boolean; equipment: boolean };

/**
 * 카탈로그를 서버에서 받아 폼의 제안 목록으로 쓴다(ADR-038).
 *
 * 클라에 목록을 복제하면 어휘가 두 곳에 살게 되고, 그게 이 카탈로그가 없애려던
 * 드리프트다. 실패하면 빈 목록 — freeSolo 라 입력은 계속 가능하고, 서버가
 * 어차피 거절한다.
 */
export function useCapabilityOptions(subject: 'robot' | 'equipment'): string[] {
  const [options, setOptions] = useState<string[]>([]);
  useEffect(() => {
    let alive = true;
    void apiClient
      .get<CapabilityEntry[]>('/capabilities')
      .then((entries) => {
        if (alive) setOptions(entries.filter((e) => e[subject]).map((e) => e.id));
      })
      .catch(() => {
        if (alive) setOptions([]);
      });
    return () => {
      alive = false;
    };
  }, [subject]);
  return options;
}

/** 폼이 편집할 수 있는 문자열 항목만 추출한다(표시·편집용). */
export function asStringArray(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string') : [];
}

/**
 * 저장용 병합 — 폼이 편집한 문자열 목록 + 원본의 비문자열 항목(보존).
 *
 * 원본이 배열이 아니면(서버 계약상 비정상) 편집 결과만 쓴다.
 */
export function mergeCapabilities(original: unknown, edited: readonly string[]): string[] {
  const preserved = Array.isArray(original)
    ? original.filter((v) => typeof v !== 'string')
    : [];
  return [...normalizeChips(edited), ...preserved] as string[];
}
