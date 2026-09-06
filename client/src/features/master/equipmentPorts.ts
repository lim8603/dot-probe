import type { TFunction } from 'i18next';
import { type CellArray, parseCellArray, summarizeCellArray } from '../../components/master/cellArray';

/**
 * 설비 타입 「포트 배열」 한 줄 요약 — 시안 `portSummary`: 「2포트 · 1×2」, 단이 둘 이상이면
 * 「 · 3단」, 꺼진 포트가 있으면 「 · 비활성 1」. 타입 카드와 개체 패널 머리가 같은 글자를 쓴다.
 */
export function formatPortSummary(ports: unknown, t: TFunction<'solution'>): string | null {
  const arr: CellArray = parseCellArray(ports);
  const summary = summarizeCellArray(arr);
  if (summary.count === 0) return null;
  let text = t('equipments.ports.summary', { count: summary.count, rows: arr.rows, cols: arr.cols });
  if (arr.levels > 1) text += ` · ${t('equipments.ports.levels', { levels: arr.levels })}`;
  if (summary.disabled > 0) text += ` · ${t('cellArray.disabledCount', { count: summary.disabled })}`;
  return text;
}
