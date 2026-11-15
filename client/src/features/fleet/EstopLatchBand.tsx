import { useState } from 'react';
import { Alert, Button, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { WarningAmber as WarningAmberIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { usePermission } from '../auth/usePermission';

export interface EstopLatchBandProps {
  /** Ends the fleet's hold; the caller reads the fleet status again once it lands. */
  onRelease: () => Promise<void>;
}

/**
 * The emergency stop the fleet holds, over the control map until an administrator releases it.
 *
 * While held the fleet assigns nothing and resumes nothing, and no alarm says so on its own; without
 * this band the floor would look stopped for no reason. Everyone sees it; the release button shows
 * only to those allowed to press it, and the band's text says who that is. Releasing asks first,
 * because work starts moving again. See ADR-088.
 */
export default function EstopLatchBand({ onRelease }: EstopLatchBandProps) {
  const { t } = useTranslation('fleet');
  const canRelease = usePermission('fleet:releaseEstop');
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  return (
    <>
      <Alert
        data-estop-latched
        severity="error"
        icon={<WarningAmberIcon fontSize="inherit" />}
        sx={{ flexShrink: 0 }}
        action={
          canRelease ? (
            <Button
              size="small"
              variant="outlined"
              color="inherit"
              data-estop-release
              onClick={() => {
                setError(null);
                setConfirming(true);
              }}
            >
              {t('live.estopRelease')}
            </Button>
          ) : undefined
        }
      >
        {t('live.estopLatched')}
      </Alert>
      {confirming && (
        <FormDialogFrame
          open
          narrow
          title={t('live.estopRelease')}
          onSubmit={(e) => {
            e.preventDefault();
            setBusy(true);
            setError(null);
            onRelease()
              .then(() => setConfirming(false))
              .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
              .finally(() => setBusy(false));
          }}
          onClose={() => setConfirming(false)}
          busy={busy}
          submitLabel={t('live.estopRelease')}
          submitColor="warning"
          banner={
            error ? (
              <Alert severity="error" sx={{ mb: 2 }}>
                {t('live.estopReleaseFailed', { reason: error })}
              </Alert>
            ) : undefined
          }
        >
          <Typography sx={{ fontSize: fs.body }}>{t('live.estopReleaseLine')}</Typography>
        </FormDialogFrame>
      )}
    </>
  );
}
