import { useState } from 'react';
import { Alert, Button, Stack, Tooltip, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { Warning as WarningIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { RELEASE_REASONS, type ReleaseReason } from './breaker';
import { popupNotice } from './popupNotice';

/**
 * The popup's notice that the fleet holds the robot until a person has seen to it, with the way out:
 * the person releases it. One confirmation, which asks after each thing that holds it, since releasing
 * it sends the robot work again. Not hidden by role: the fleet takes any token, as it does for
 * resuming a held mission.
 */
export default function BreakerSection({
  robot,
  reasons,
  onRelease,
  blockedReason,
}: {
  /** Display name of the robot. */
  robot: string;
  /** What holds the robot that a release lets go; none hides the notice. */
  reasons: readonly ReleaseReason[];
  /** Releases the robot and says how it went; rejects when the fleet could not. */
  onRelease?: () => Promise<void>;
  /** Why it cannot be released now (rewind); the button stays visible and disabled. */
  blockedReason?: string;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  /** What held the robot when the person pressed; null while no question is open. */
  const [asked, setAsked] = useState<readonly ReleaseReason[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // One release lets go of all, so what comes to hold the robot meanwhile is asked after too. What has
  // gone meanwhile stays, so the question does not empty under the person reading it.
  const asks = asked && RELEASE_REASONS.filter((reason) => asked.includes(reason) || reasons.includes(reason));
  const close = () => {
    setAsked(null);
    setError(null);
  };

  return (
    <>
      {reasons.length > 0 && (
        // One row: the popup is held to the map's height, and the way out must not be below the fold. The
        // alarm's sentence says what to look at.
        <Stack direction="row" alignItems="center" spacing={0.75} data-popup-breaker={reasons.join(' ')} sx={popupNotice(theme)}>
          <WarningIcon sx={{ fontSize: 15, color: 'warning.dark', flex: 'none' }} />
          <Typography sx={{ flex: 1, minWidth: 0, fontSize: fs.caption, fontWeight: 700, color: 'warning.dark' }}>
            {reasons.map((reason) => t(`breaker.title.${reason}`)).join(' · ')}
          </Typography>
          {onRelease && (
            <Tooltip title={blockedReason ?? ''}>
              <span>
                <Button
                  variant="outlined"
                  color="inherit"
                  size="small"
                  disabled={blockedReason !== undefined}
                  onClick={() => setAsked(reasons)}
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
      {asks && onRelease && (
        <FormDialogFrame
          open
          narrow
          title={t('breaker.dialogTitle')}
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
          <Stack spacing={1}>
            {asks.map((reason) => (
              <Typography key={reason} data-release-asks={reason} sx={{ fontSize: fs.body }}>
                {t(`breaker.confirm.${reason}`)}
              </Typography>
            ))}
            <Typography sx={{ fontSize: fs.body }}>{t('breaker.effect')}</Typography>
          </Stack>
        </FormDialogFrame>
      )}
    </>
  );
}
