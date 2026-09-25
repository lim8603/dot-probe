import type { TFunction } from 'i18next';
import { type CellArray, parseCellArray, summarizeCellArray } from '../../components/master/cellArray';

/**
 * One-line summary of an equipment type's port array, e.g. "2 ports · 1x2", plus " · 3 levels" when
 * there is more than one level and " · 1 disabled" when some ports are off.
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
