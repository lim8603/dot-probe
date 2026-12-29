import { useRef, useState, type ReactNode } from 'react';
import { Alert, Checkbox, FormControlLabel, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { WarningAmber as WarningIcon } from '../../components/icons';
import { fontFamily, fs } from '../../theme/tokens';
import type { HeldMission } from './heldApi';
import { isOrdered, payloadIdRefusal } from './payloadIdentity';
import { useOnMismatch, type OnMismatch } from './useOnMismatch';

/**
 * A person reads the label of the payload aboard and enters what it says, where the robot could not.
 *
 * The order's identifier is not shown: the check is worth something only while the person reads the
 * label rather than the screen. One that differs is not sent at once. The fleet takes it for good, and
 * by its policy the order may fail for it, so a slip of the hand is caught by asking for a second look
 * at the label.
 */
export default function EnterPayloadIdDialog({
  row,
  subtitle,
  facts,
  payloadType,
  onClose,
  onEnter,
}: {
  row: HeldMission;
  subtitle: string;
  /** Where the payload is and how that is known. */
  facts: ReactNode;
  /** The type of the payload the order names, empty where it names none; null when the order is not known. */
  payloadType: string | null;
  onClose: () => void;
  /**
   * Sends the identifier; `ordered` says whether it is the order's own, `onMismatch` what the fleet does
   * with one that is not, where that is known. Rejects with the fleet's reason.
   */
  onEnter: (row: HeldMission, payloadId: string, ordered: boolean, onMismatch: OnMismatch | null) => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const [typed, setTyped] = useState('');
  const [differs, setDiffers] = useState(false);
  const [looked, setLooked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null);
  const onMismatch = useOnMismatch(payloadType);

  const refusal = payloadIdRefusal(t, typed);
  const why = refusal ?? (differs && !looked ? t('payloadId.lookFirst') : null);
  return (
    <FormDialogFrame
      open
      narrow
      title={t('payloadId.enter')}
      subtitle={subtitle}
      onSubmit={(e) => {
        e.preventDefault();
        if (why) return;
        const ordered = isOrdered(typed, row.payload_identity);
        if (!ordered && !differs) {
          setDiffers(true);
          // A label scanner types into the field: what it reads next replaces this.
          field.current?.select();
          return;
        }
        setBusy(true);
        setError(null);
        onEnter(row, typed.trim(), ordered, onMismatch)
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitColor={differs ? 'warning' : 'primary'}
      submitLabel={differs ? t('payloadId.submitWrong') : t('payloadId.submit')}
      submitDisabled={why !== null}
      submitWhy={why ?? undefined}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('held.failed', { reason: error })}</Alert> : undefined}
    >
      {facts}
      <Typography sx={{ fontSize: fs.body }}>{t('payloadId.instruct')}</Typography>
      <TextField
        autoFocus
        inputRef={field}
        label={t('payloadId.field')}
        value={typed}
        onChange={(e) => {
          setTyped(e.target.value);
          setDiffers(false);
          setLooked(false);
        }}
        error={typed !== '' && refusal !== null}
        helperText={typed !== '' && refusal !== null ? refusal : undefined}
        slotProps={{
          htmlInput: {
            'data-payload-id': true,
            autoComplete: 'off',
            spellCheck: false,
            style: { fontFamily: fontFamily.mono },
          },
        }}
      />
      {!row.payload_identity?.expected && (
        <Typography data-payload-id-any sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {t('payloadId.noneOrdered')}
        </Typography>
      )}
      {differs && (
        <>
          <Alert severity="warning" icon={<WarningIcon fontSize="inherit" />} data-payload-id-differs>
            {`${t('payloadId.differs')} ${t(`payloadId.then.${onMismatch ?? 'unknown'}`)}`}
          </Alert>
          <FormControlLabel
            data-payload-id-looked
            control={<Checkbox size="small" checked={looked} onChange={(e) => setLooked(e.target.checked)} />}
            label={<Typography sx={{ fontSize: fs.body }}>{t('payloadId.looked')}</Typography>}
            sx={{ m: 0 }}
          />
        </>
      )}
    </FormDialogFrame>
  );
}
