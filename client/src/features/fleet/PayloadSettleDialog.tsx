import { useState } from 'react';
import { Alert, Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { Info as InfoIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import type { RobotPayload } from './payloadMemory';

export interface PayloadSettleDialogProps {
  /** Display name of the robot. */
  robot: string;
  payload: RobotPayload;
  /** What the person says is aboard. */
  aboard: boolean;
  /** Whether the robot has a held mission: a refusal then sends the person to the held list. */
  held: boolean;
  onSettle: (aboard: boolean) => Promise<'settled' | 'busy'>;
  onOpenHeld: () => void;
  onOpenOrders: () => void;
  onClose: () => void;
}

/**
 * A person says whether a payload is aboard a robot (ADR-035), settling the fleet's
 * memory; who did it is recorded.
 *
 * The same side as the memory is a confirmation too: someone on site saying "I looked" is worth a
 * record. A refusal (409) is not a failure: the robot has work under way or held, whose own evidence
 * says where its payload is, so the dialog turns into directions to that work.
 */
export default function PayloadSettleDialog({
  robot,
  payload,
  aboard,
  held,
  onSettle,
  onOpenHeld,
  onOpenOrders,
  onClose,
}: PayloadSettleDialogProps) {
  const { t } = useTranslation('fleet');
  const [busy, setBusy] = useState(false);
  const [refused, setRefused] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const word = (v: boolean) => t(v ? 'payload.aboard' : 'payload.empty');
  const title = t(aboard ? 'payload.confirmAboardTitle' : 'payload.confirmEmptyTitle');

  if (refused) {
    return (
      <FormDialogFrame
        open
        narrow
        title={title}
        subtitle={robot}
        onSubmit={(e) => {
          e.preventDefault();
          onClose();
          if (held) onOpenHeld();
          else onOpenOrders();
        }}
        onClose={onClose}
        cancelLabel={t('payload.close')}
        submitLabel={t(held ? 'payload.goHeld' : 'payload.goOrders')}
      >
        <Alert severity="info" icon={<InfoIcon fontSize="inherit" />} data-payload-busy>
          {t(held ? 'payload.busyHeld' : 'payload.busyWork')}
        </Alert>
      </FormDialogFrame>
    );
  }

  const same = payload.aboard === aboard;
  // What the robot's sensor will make of the new memory: the fleet clears or raises its mismatch alarm
  // once the robot has no work under way.
  const sensorLine =
    payload.sensor === null
      ? t('payload.sensorNone')
      : payload.sensor === aboard
        ? payload.mismatch
          ? t('payload.sensorClears')
          : null
        : t('payload.sensorRaises', { sensor: word(payload.sensor) });
  const sensorWarns = payload.sensor !== null && payload.sensor !== aboard;

  return (
    <FormDialogFrame
      open
      narrow
      title={title}
      subtitle={robot}
      onSubmit={(e) => {
        e.preventDefault();
        setBusy(true);
        setError(null);
        onSettle(aboard)
          .then((result) => (result === 'busy' ? setRefused(true) : onClose()))
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('payload.confirm')}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('payload.failed', { reason: error })}</Alert> : undefined}
    >
      <Box
        sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.75, rowGap: 1, alignItems: 'baseline' }}
      >
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('payload.memory')}</Typography>
        <Typography sx={{ fontSize: fs.body, fontWeight: 600 }} data-payload-change>
          {same
            ? t('payload.unchanged', { value: word(aboard) })
            : `${word(payload.aboard)} → ${word(aboard)}`}
        </Typography>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('payload.after')}</Typography>
        <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>
          {t(aboard ? 'payload.afterAboard' : 'payload.afterEmpty')}
        </Typography>
      </Box>
      {sensorLine && (
        <Typography
          data-payload-sensor-line
          sx={{ fontSize: fs.caption, fontWeight: 600, color: sensorWarns ? 'warning.dark' : 'text.secondary' }}
        >
          {sensorLine}
        </Typography>
      )}
    </FormDialogFrame>
  );
}
