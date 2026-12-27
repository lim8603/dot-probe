import { useState } from 'react';
import { Alert, Checkbox, FormControlLabel, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';
import type { OtherFleetRefusal } from '../settings/pairSettings';

/**
 * A person says the pair's other fleet is stopped, where no agent answers for it or the start takes
 * over from it.
 *
 * Nothing the console reads can tell, and a wrong word has two fleets drive the same robots. So the
 * start waits for the check at that host. One without the last records here is told as well that orders
 * may be missing, and whether the other host has them or nobody knows: how many are missing, or whether
 * any, is known to no one.
 */
export default function OtherFleetSeenDialog({
  other,
  action,
  onConfirm,
  onClose,
}: {
  other: OtherFleetRefusal;
  /** What goes on once the word is given. */
  action: 'start' | 'install';
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  const [checked, setChecked] = useState(false);
  const names = { other: other.host, host: other.startHost };
  const check = t(other.records ? 'fleetPairs.seen.checkTakesOver' : 'fleetPairs.seen.check', names);
  return (
    <FormDialogFrame
      open
      narrow
      title={t(`fleetPairs.seen.title.${action}`, { host: other.startHost })}
      onSubmit={(e) => {
        e.preventDefault();
        if (checked) onConfirm();
      }}
      onClose={onClose}
      submitLabel={t(action === 'start' ? 'software.ops.start' : 'software.ops.installGo')}
      submitColor="warning"
      submitDisabled={!checked}
      submitWhy={t('fleetPairs.seen.checkFirst')}
      footerCaption={t('fleetPairs.seen.onRecord')}
    >
      <Alert severity="warning">{t('fleetPairs.seen.risk', names)}</Alert>
      {other.records && (
        <Alert severity="warning" data-may-lack-orders={other.records}>
          {t(`fleetPairs.seen.mayLack.${other.records}`, names)}
        </Alert>
      )}
      <FormControlLabel
        control={
          <Checkbox checked={checked} onChange={(e) => setChecked(e.target.checked)} inputProps={{ 'aria-label': check }} />
        }
        label={<Typography sx={{ fontSize: fs.body }}>{check}</Typography>}
      />
    </FormDialogFrame>
  );
}
