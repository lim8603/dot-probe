import { useState } from 'react';
import { Alert, Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { Info as InfoIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { slotWords, type PayloadSettleResult, type RobotPayload } from './payloadMemory';

export interface PayloadSettleDialogProps {
  /** Display name of the robot. */
  robot: string;
  payload: RobotPayload;
  /** What the person says is aboard. */
  aboard: boolean;
  /**
   * Whether the console's held list names the robot. Only a refusal that does not say which work it
   * is falls back on it: the list is polled and may be behind the fleet.
   */
  held: boolean;
  onSettle: (aboard: boolean) => Promise<PayloadSettleResult>;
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
 * says where its payload is, so the dialog turns into directions to that work, the one the fleet named.
 *
 * Of a robot with several slots the word is on all of them: "none" empties every slot, and "aboard"
 * names none. The dialog says so, and which slots are known to hold a payload.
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
  /** The work a refusal points to; `null` until one. */
  const [refused, setRefused] = useState<'held' | 'work' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const word = (v: boolean) => t(v ? 'payload.aboard' : 'payload.empty');
  const { deck } = payload;
  const title = t(
    aboard ? 'payload.confirmAboardTitle' : deck ? 'payload.deck.confirmEmptyTitle' : 'payload.confirmEmptyTitle',
  );
  const holding = deck?.slots.filter((slot) => slot.carrying === 'present') ?? [];

  if (refused) {
    const toHeld = refused === 'held';
    return (
      <FormDialogFrame
        open
        narrow
        title={title}
        subtitle={robot}
        onSubmit={(e) => {
          e.preventDefault();
          onClose();
          if (toHeld) onOpenHeld();
          else onOpenOrders();
        }}
        onClose={onClose}
        cancelLabel={t('payload.close')}
        submitLabel={t(toHeld ? 'payload.goHeld' : 'payload.goOrders')}
      >
        <Alert severity="info" icon={<InfoIcon fontSize="inherit" />} data-payload-busy>
          {t(toHeld ? 'payload.busyHeld' : 'payload.busyWork')}
        </Alert>
      </FormDialogFrame>
    );
  }

  const same = payload.aboard === aboard;
  // What the robot's sensor will make of the new memory: the fleet clears or raises its mismatch alarm
  // once the robot has no work under way.
  const sensorLine =
    payload.sensor === null
      ? // Slots with sensors that do not all read leave the robot without one reading, not without sensors.
        deck?.slots.some((slot) => typeof slot.load === 'boolean')
        ? null
        : t('payload.sensorNone')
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
          .then((result) => {
            if (result === 'settled') onClose();
            else if (result === 'refused') setRefused(held ? 'held' : 'work');
            else setRefused(result === 'held' ? 'held' : 'work');
          })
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
        {holding.length > 0 && (
          <>
            <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('payload.deck.holding')}</Typography>
            <Typography sx={{ fontSize: fs.body, fontWeight: 600, overflowWrap: 'anywhere' }} data-payload-holding>
              {holding.map((slot) => [slot.slot, slotWords(slot)].filter(Boolean).join(' ')).join(', ')}
            </Typography>
          </>
        )}
      </Box>
      {deck && (!aboard || !payload.aboard) && (
        <Typography data-payload-deck-line sx={{ fontSize: fs.caption, fontWeight: 600, color: 'warning.dark' }}>
          {t(aboard ? 'payload.deck.aboardNowhere' : 'payload.deck.emptiesAll', { count: deck.slots.length })}
        </Typography>
      )}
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
