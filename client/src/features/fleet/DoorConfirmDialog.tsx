import { useState } from 'react';
import { Alert, Box, Checkbox, FormControlLabel, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';
import { DOOR_LEFT_OPEN_CODE } from './doors';

/** What the left-open alarm says, worded for the dialog and the popup. */
export interface DoorLeftOpenFacts {
  robot: string;
  task: string;
  stage: string;
  /** How long it has stood, `m:ss`. */
  elapsed: string;
}

export interface DoorConfirmDialogProps {
  /** Display name of the door. */
  door: string;
  facts: DoorLeftOpenFacts;
  onConfirm: () => Promise<'confirmed' | 'notOpen'>;
  onClose: () => void;
}

/**
 * A person says they saw the door closed on site (ADR-102): the fleet clears the left-open alarm and
 * records who said so.
 *
 * The person states the door's state, not an alarm to dismiss, so the dialog names the facts the
 * alarm carries and asks for the on-site check before it lets them confirm. Nothing standing any
 * more (a robot closed it, or someone confirmed it first) closes the dialog: there is nothing left to
 * say.
 */
export default function DoorConfirmDialog({ door, facts, onConfirm, onClose }: DoorConfirmDialogProps) {
  const { t } = useTranslation('fleet');
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const rows: Array<[string, string]> = [
    [t('door.robot'), facts.robot],
    [t('door.task'), facts.task],
    [t('door.stage'), facts.stage],
    [t('door.raised'), facts.elapsed],
  ];

  return (
    <FormDialogFrame
      open
      narrow
      title={t('door.confirmTitle')}
      subtitle={`${door} · ${DOOR_LEFT_OPEN_CODE}`}
      onSubmit={(e) => {
        e.preventDefault();
        if (!checked) return;
        setBusy(true);
        setError(null);
        onConfirm()
          .then(() => onClose())
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('door.confirm')}
      submitDisabled={!checked}
      submitWhy={t('door.checkFirst')}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('door.failed', { reason: error })}</Alert> : undefined}
    >
      <Box
        data-door-facts
        sx={{
          display: 'grid',
          gridTemplateColumns: 'auto 1fr',
          columnGap: 1.75,
          rowGap: 0.75,
          px: 1.5,
          py: 1.25,
          border: 1,
          borderColor: 'divider',
          borderRadius: 1.5,
        }}
      >
        {rows.map(([key, value]) => (
          <Box key={key} sx={{ display: 'contents' }}>
            <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{key}</Typography>
            <Typography sx={{ fontSize: fs.body, fontWeight: 600, overflowWrap: 'anywhere' }}>{value}</Typography>
          </Box>
        ))}
      </Box>
      <FormControlLabel
        control={
          <Checkbox
            checked={checked}
            onChange={(e) => setChecked(e.target.checked)}
            inputProps={{ 'aria-label': t('door.check') }}
            data-door-check
          />
        }
        label={<Typography sx={{ fontSize: fs.body }}>{t('door.check')}</Typography>}
      />
    </FormDialogFrame>
  );
}
