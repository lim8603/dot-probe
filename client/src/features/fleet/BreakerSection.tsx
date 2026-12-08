import { useState } from 'react';
import { Alert, Button, Stack, Tooltip, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { Warning as WarningIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { popupNotice } from './popupNotice';

/**
 * The popup's notice that the fleet gives the robot no work after repeated failures, with the way
 * out: a person releases the breaker after seeing to the cause. One confirmation, since releasing it
 * sends the robot work again. Not hidden by role: the fleet takes any token, as it does for resuming
 * a held mission.
 */
export default function BreakerSection({
  robot,
  tripped,
  onRelease,
  blockedReason,
}: {
  /** Display name of the robot. */
  robot: string;
  tripped: boolean;
  /** Releases the breaker and says how it went; rejects when the fleet could not. */
  onRelease?: () => Promise<void>;
  /** Why it cannot be released now (rewind); the button stays visible and disabled. */
  blockedReason?: string;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const close = () => {
    setAsking(false);
    setError(null);
  };

  return (
    <>
      {tripped && (
        // One row: the popup is held to the map's height, and the way out must not be below the fold. The
        // alarm's sentence just above says what the breaker does.
        <Stack direction="row" alignItems="center" spacing={0.75} data-popup-breaker sx={popupNotice(theme)}>
          <WarningIcon sx={{ fontSize: 15, color: 'warning.dark', flex: 'none' }} />
          <Typography noWrap sx={{ flex: 1, minWidth: 0, fontSize: fs.caption, fontWeight: 700, color: 'warning.dark' }}>
            {t('breaker.title')}
          </Typography>
          {onRelease && (
            <Tooltip title={blockedReason ?? ''}>
              <span>
                <Button
                  variant="outlined"
                  color="inherit"
                  size="small"
                  disabled={blockedReason !== undefined}
                  onClick={() => setAsking(true)}
                  data-breaker-release
                  sx={{ fontSize: fs.help, whiteSpace: 'nowrap' }}
                >
                  {t('breaker.release')}
                </Button>
              </span>
            </Tooltip>
          )}
        </Stack>
      )}
      {/* Kept apart from the notice: the alarm may clear while the question is still on screen. */}
      {asking && onRelease && (
        <FormDialogFrame
          open
          narrow
          title={t('breaker.release')}
          subtitle={robot}
          onSubmit={(e) => {
            e.preventDefault();
            setBusy(true);
            setError(null);
            onRelease()
              .then(close)
              .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
              .finally(() => setBusy(false));
          }}
          onClose={close}
          busy={busy}
          submitLabel={t('breaker.release')}
          banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('breaker.failed', { reason: error })}</Alert> : undefined}
        >
          <Typography sx={{ fontSize: fs.body }}>{t('breaker.confirm')}</Typography>
        </FormDialogFrame>
      )}
    </>
  );
}
