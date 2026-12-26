import { useState } from 'react';
import { Box, Checkbox, FormControlLabel, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';

/**
 * A person says the robots about to leave the assignments are off the floor.
 *
 * The fleet sends other robots to the place of one that is no longer assigned and not heard, so a
 * robot taken off while it still stands there would be driven at. Nothing the console reads says
 * whether it does, so the save waits for the on-site check.
 */
export default function RemoveRobotsDialog({
  robots,
  busy,
  onConfirm,
  onClose,
}: {
  /** Names of the robots the save takes off. */
  robots: string[];
  busy: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  const [checked, setChecked] = useState(false);
  return (
    <FormDialogFrame
      open
      narrow
      title={t('detail.robots.remove.title')}
      onSubmit={(e) => {
        e.preventDefault();
        if (checked) onConfirm();
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('detail.robots.remove.submit')}
      submitDisabled={!checked}
      submitWhy={t('detail.robots.remove.checkFirst')}
    >
      <Box
        data-testid="remove-robots-names"
        sx={{
          px: 1.5,
          py: 1.25,
          border: 1,
          borderColor: 'divider',
          borderRadius: 1.5,
          maxHeight: 160,
          overflowY: 'auto',
        }}
      >
        <Typography sx={{ fontSize: fs.body, fontWeight: 600, overflowWrap: 'anywhere' }}>{robots.join(' · ')}</Typography>
      </Box>
      <Typography sx={{ fontSize: fs.body }}>{t('detail.robots.remove.place')}</Typography>
      <Typography sx={{ fontSize: fs.body }}>{t('detail.robots.remove.orders')}</Typography>
      <FormControlLabel
        control={
          <Checkbox
            checked={checked}
            onChange={(e) => setChecked(e.target.checked)}
            inputProps={{ 'aria-label': t('detail.robots.remove.check') }}
          />
        }
        label={<Typography sx={{ fontSize: fs.body }}>{t('detail.robots.remove.check')}</Typography>}
      />
    </FormDialogFrame>
  );
}
