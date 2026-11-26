import type { GridComparatorFn } from '@mui/x-data-grid';

import { compareNames } from '../../lib/nameOrder';

/** Whether a cell holds nothing to order by. */
function isEmptyCell(value: unknown): boolean {
  return value === null || value === undefined || value === '';
}

/**
 * The order a text column sorts in when it brings none of its own: names as a person reads them, the
 * numbers inside by value ({@link compareNames}), empty cells after the rest. A list the server sorts
 * keeps the server's order.
 */
export const nameComparator: GridComparatorFn = (a, b) => {
  if (isEmptyCell(a) || isEmptyCell(b)) return Number(isEmptyCell(a)) - Number(isEmptyCell(b));
  // A number held in a column typed as text reads by value: as text, 1.10 would follow 1.5.
  if (typeof a === 'number' && typeof b === 'number') return a - b;
  return compareNames(String(a), String(b));
};
