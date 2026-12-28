import type { ElementType, ReactNode } from 'react';
import { IconButton, Tooltip, type IconButtonProps } from '@mui/material';

export interface RowIconButtonProps extends Omit<IconButtonProps, 'size' | 'title' | 'color'> {
  /**
   * Name; the tooltip and the accessible name carry the same text (icon-map: the tooltip text
   * carries the meaning).
   */
  title: string;
  /** A different tooltip sentence (such as why the action is blocked). The accessible name stays `title`. */
  tooltip?: ReactNode;
  /** Colour carries meaning: grey by default, `error` = cannot be undone, `primary` = emphasis. */
  color?: 'default' | 'primary' | 'error';
  component?: ElementType;
  to?: string;
}

/**
 * Action button **inside** a grid or list row: 28×28, 1px border, radius 4, the tooltip is its
 * name.
 *
 * Header actions are outlined text buttons; inside a row it is only this. Sizes that vary by
 * place make icons in the same line wobble. A disabled button fires no events, so the tooltip
 * wraps a `span`.
 */
export default function RowIconButton({
  title,
  tooltip,
  color = 'default',
  disabled,
  sx,
  children,
  ...rest
}: RowIconButtonProps) {
  const button = (
    <IconButton
      aria-label={title}
      disabled={disabled}
      sx={{
        width: 28,
        height: 28,
        p: 0,
        border: '1px solid',
        borderColor: 'divider',
        borderRadius: 1,
        color: color === 'default' ? 'text.secondary' : `${color}.main`,
        '&.Mui-disabled': { borderColor: 'action.disabledBackground' },
        '& .MuiSvgIcon-root': { fontSize: 18 },
        ...sx,
      }}
      {...rest}
    >
      {children}
    </IconButton>
  );
  return (
    <Tooltip title={tooltip ?? title}>
      {disabled ? <span style={{ display: 'inline-flex' }}>{button}</span> : button}
    </Tooltip>
  );
}
