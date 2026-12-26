import { useState } from 'react';
import { Alert, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';

/**
 * Asks before a fleet is stopped: the robots it drives stop with it unless the pair's other fleet takes
 * over, and the console cannot promise that it will. The failure stays on the question, as the fleet
 * is then still running.
 */
export default function StopFleetDialog({
  host,
  installId,
  onStopped,
  onClose,
}: {
  host: string;
  installId: string;
  onStopped: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <FormDialogFrame
      open
      narrow
      title={t('fleetPairs.stop.title', { host })}
      onSubmit={(e) => {
        e.preventDefault();
        setBusy(true);
        setError(null);
        apiClient
          .post(`/sw-instances/${installId}/control`, { verb: 'Stop' })
          .then(() => {
            onStopped();
            onClose();
          })
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('software.ops.stop')}
      submitColor="warning"
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('fleetPairs.stop.failed', { reason: error })}</Alert> : undefined}
    >
      <Typography sx={{ fontSize: fs.body }}>{t('fleetPairs.stop.body')}</Typography>
    </FormDialogFrame>
  );
}
