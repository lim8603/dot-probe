import { useState } from 'react';
import { Alert, Box, Chip, List, ListItemButton, ListItemText, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../CrudForm/FormDialogFrame';
import { Check } from '../icons';
import { moveFocusInList } from '../keyboard';
import { fs } from '../../theme/tokens';

export interface SwapOption {
  id: string;
  name: string;
  /** One line under the name: a spec summary (drive and load slots, or dimensions, weight and handling). */
  meta?: string;
  /** Generic (system-provided) row, shown with a chip. */
  generic?: boolean;
}

/**
 * Dialog that swaps an instance's type or model. Picking a candidate turns the primary
 * button into "Swap". The caller filters candidates (same kind, real types only); the server
 * enforces the same rule, so this dialog only picks. See ADR-069.
 */
export default function TypeSwapDialog({
  open,
  title,
  subtitle,
  note,
  emptyText,
  pickLabel,
  applyLabel,
  options,
  busy = false,
  onClose,
  onApply,
}: {
  open: boolean;
  title: string;
  subtitle: string;
  /** One line on what stays and what must be compatible. */
  note: string;
  emptyText: string;
  /** Primary button label while nothing is picked. */
  pickLabel: string;
  applyLabel: string;
  options: SwapOption[];
  busy?: boolean;
  onClose: () => void;
  onApply: (id: string) => void;
}) {
  const { t: tc } = useTranslation('common');
  // Clear the pick on close or apply so the next open starts fresh.
  const [picked, setPicked] = useState<string | null>(null);
  const close = () => {
    setPicked(null);
    onClose();
  };

  return (
    <FormDialogFrame
      narrow
      open={open}
      title={title}
      onSubmit={(e) => {
        e.preventDefault();
        if (!picked) return;
        onApply(picked);
        setPicked(null);
      }}
      onClose={close}
      busy={busy}
      submitLabel={picked ? applyLabel : pickLabel}
      submitDisabled={!picked}
      cancelLabel={tc('action.cancel')}
    >
      <Typography variant="body2" color="text.secondary">
        {subtitle}
      </Typography>
      {options.length === 0 ? (
        <Alert severity="info" variant="outlined">
          {emptyText}
        </Alert>
      ) : (
        <List
          disablePadding
          role="radiogroup"
          aria-label={subtitle}
          onKeyDown={(event) => moveFocusInList(event, 'radio')?.click()}
          sx={{ border: 1, borderColor: 'divider', borderRadius: 1 }}
        >
          {options.map((option, index) => {
            const on = option.id === picked;
            return (
              <ListItemButton
                key={option.id}
                selected={on}
                onClick={() => setPicked(option.id)}
                role="radio"
                aria-checked={on}
                // One tab stop: the picked choice, or the first while none is.
                tabIndex={on || (picked === null && index === 0) ? 0 : -1}
                sx={{ py: 0.75 }}
              >
                <ListItemText
                  primary={
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                      <Typography variant="body2" sx={{ fontWeight: on ? 700 : 500 }}>
                        {option.name}
                      </Typography>
                      {option.generic && (
                        <Chip variant="outlined" label={tc('typeSwap.generic')} sx={{ height: 20, fontSize: fs.tag }} />
                      )}
                    </Box>
                  }
                  secondary={option.meta}
                  slotProps={{ secondary: { variant: 'caption', noWrap: true } }}
                />
                {on && <Check fontSize="small" color="primary" />}
              </ListItemButton>
            );
          })}
        </List>
      )}
      <Alert severity="warning" variant="outlined" icon={false}>
        {note}
      </Alert>
    </FormDialogFrame>
  );
}
