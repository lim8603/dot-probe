import { useState } from 'react';
import { Alert, Checkbox, FormControlLabel, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';
import type { OtherFleetRefusal } from '../settings/pairSettings';

/**
 * A person says the pair's other fleet is stopped, where no agent answers for it.
 *
 * Nothing the console reads can tell, and a wrong word has two fleets drive the same robots. So the
 * start waits for the check at that host, and says how the other fleet may come back later: its agent
 * keeps the start options it was last given, and a change made here reaches it only once it answers.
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
  const check = t('fleetPairs.seen.check', { other: other.host });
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
      <Alert severity="warning">{t('fleetPairs.seen.risk', { other: other.host })}</Alert>
      <Typography sx={{ fontSize: fs.body }}>{t('fleetPairs.seen.autostart', { other: other.host })}</Typography>
      <FormControlLabel
        control={
          <Checkbox checked={checked} onChange={(e) => setChecked(e.target.checked)} inputProps={{ 'aria-label': check }} />
        }
        label={<Typography sx={{ fontSize: fs.body }}>{check}</Typography>}
      />
    </FormDialogFrame>
  );
}
