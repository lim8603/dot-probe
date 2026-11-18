import { type ReactNode } from 'react';
import { Tooltip } from '@mui/material';

/**
 * A field label that keeps the field's explanation in a tooltip.
 *
 * Screens show only the reason of the moment, so what a field means goes on hover over its name
 * instead of a helper line under it. `describeChild` matters: by default a tooltip renames its child
 * to the tooltip text, which would turn the field's accessible name into the explanation; this way
 * the name stays the label and the explanation is its description.
 */
export default function HintLabel({ label, hint }: { label: string; hint: ReactNode }) {
  return (
    <Tooltip title={hint} describeChild placement="top-start">
      <span style={{ cursor: 'help' }}>{label}</span>
    </Tooltip>
  );
}
