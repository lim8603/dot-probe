import { useState } from 'react';
import { Alert, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';
import type { OrderLive } from './fleetTypes';

/**
 * Has the work of an order held for a person, where its robot may carry the payload and does not go
 * on. The upstream may not withdraw such an order, so this is how a person comes to end it: held, it
 * is resumed, sent elsewhere or settled. Until then it stays, even once its robot is back, which the
 * dialog says before it is asked for.
 *
 * The robot may take the work up again while the dialog stands open; the fleet refuses the hold then,
 * and its reason shows here.
 */
export default function HoldMissionDialog({
  order,
  onClose,
  onHold,
}: {
  order: OrderLive;
  onClose: () => void;
  /** Rejects with the fleet's reason. */
  onHold: () => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <FormDialogFrame
      open
      narrow
      title={t('orderList.hold')}
      subtitle={order.external_id}
      onSubmit={(e) => {
        e.preventDefault();
        setBusy(true);
        setError(null);
        onHold()
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('orderList.holdSubmit')}
      banner={
        error ? (
          <Alert severity="error" data-hold-failed sx={{ mb: 2 }}>
            {t('orderList.holdFailed', { reason: error })}
          </Alert>
        ) : undefined
      }
    >
      <Typography sx={{ fontSize: fs.body }}>{t('orderList.holdLine')}</Typography>
    </FormDialogFrame>
  );
}
