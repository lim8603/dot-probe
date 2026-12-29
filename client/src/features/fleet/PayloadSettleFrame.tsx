import { useState, type ReactNode } from 'react';
import { Alert, Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { Info as InfoIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import type { PayloadSettleResult, PayloadWord, RobotPayload } from './payloadMemory';

/** What the dialogs that settle a robot's payload are opened with. */
export interface PayloadSettleActs {
  /** Display name of the robot. */
  robot: string;
  onSettle: (word: PayloadWord) => Promise<PayloadSettleResult>;
  onOpenHeld: () => void;
  onOpenOrders: () => void;
  onClose: () => void;
}

/**
 * The frame a person's word on a robot's payload is sent from (ADR-035); who did it is recorded.
 *
 * A refusal (409) is not a failure: the robot has work under way or held, whose own evidence says where
 * its payload is, so the dialog turns into directions to that work, the one the fleet named.
 */
export default function PayloadSettleFrame({
  robot,
  title,
  word,
  why,
  held,
  onSettle,
  onOpenHeld,
  onOpenOrders,
  onClose,
  children,
}: PayloadSettleActs & {
  title: string;
  /** What the person says; `null` until they have said all of it. */
  word: PayloadWord | null;
  /** What is still to be said, while `word` is `null`. */
  why?: string;
  /**
   * Whether the console's held list names work the word is on. Only a refusal that does not say which
   * work it is falls back on it: the list is polled and may be behind the fleet.
   */
  held: boolean;
  children: ReactNode;
}) {
  const { t } = useTranslation('fleet');
  const [busy, setBusy] = useState(false);
  /** The work a refusal points to; `null` until one. */
  const [refused, setRefused] = useState<'held' | 'work' | null>(null);
  const [error, setError] = useState<string | null>(null);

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

  return (
    <FormDialogFrame
      open
      narrow
      title={title}
      subtitle={robot}
      onSubmit={(e) => {
        e.preventDefault();
        if (!word) return;
        setBusy(true);
        setError(null);
        onSettle(word)
          .then((result) => {
            if (result === 'laden' || result === 'clear') onClose();
            else if (result === 'refused') setRefused(held ? 'held' : 'work');
            else setRefused(result === 'held' ? 'held' : 'work');
          })
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('payload.confirm')}
      submitDisabled={word === null}
      submitWhy={why}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('payload.failed', { reason: error })}</Alert> : undefined}
    >
      {children}
    </FormDialogFrame>
  );
}

/**
 * What a word changes: the memory it is on, and what the robot does from then on.
 *
 * The same side as the memory is a confirmation too: someone on site saying "I looked" is worth a
 * record.
 */
export function SettleEffect({
  remembered,
  aboard,
  carries,
}: {
  /** What the fleet remembers there now. */
  remembered: boolean;
  /** What the person says is there. */
  aboard: boolean;
  /**
   * Whether a payload is remembered aboard the robot from then on, which other slots have a part in;
   * `null` says nothing of it, where only the fleet's answer tells.
   */
  carries: boolean | null;
}) {
  const { t } = useTranslation('fleet');
  const word = (v: boolean) => t(v ? 'payload.aboard' : 'payload.empty');
  return (
    <Box
      sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.75, rowGap: 1, alignItems: 'baseline' }}
    >
      <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('payload.memory')}</Typography>
      <Typography sx={{ fontSize: fs.body, fontWeight: 600 }} data-payload-change>
        {remembered === aboard
          ? t('payload.unchanged', { value: word(aboard) })
          : `${word(remembered)} → ${word(aboard)}`}
      </Typography>
      {carries !== null && (
        <>
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{t('payload.after')}</Typography>
          <Typography sx={{ fontSize: fs.body, fontWeight: 600 }} data-payload-after={carries ? 'aboard' : 'empty'}>
            {t(carries ? 'payload.afterAboard' : 'payload.afterEmpty')}
          </Typography>
        </>
      )}
    </Box>
  );
}

/**
 * What the robot's load sensor will make of a word on the whole robot: the fleet clears or raises its
 * mismatch alarm once the robot has no work under way.
 */
export function SensorLine({ payload, aboard }: { payload: RobotPayload; aboard: boolean }) {
  const { t } = useTranslation('fleet');
  const { sensor } = payload;
  // Slots with sensors that do not all read leave the robot without one reading, not without sensors.
  const sensed = payload.deck?.slots.some((slot) => typeof slot.load === 'boolean') ?? false;
  if (sensor === null) return sensed ? null : <LineUnder text={t('payload.sensorNone')} />;
  if (sensor !== aboard) {
    return <LineUnder warns text={t('payload.sensorRaises', { sensor: t(sensor ? 'payload.aboard' : 'payload.empty') })} />;
  }
  return payload.mismatch ? <LineUnder text={t('payload.sensorClears')} /> : null;
}

/** A line under what a word changes, on what a load sensor makes of it. */
export function LineUnder({ text, warns = false }: { text: string; warns?: boolean }) {
  return (
    <Typography
      data-payload-sensor-line
      sx={{ fontSize: fs.caption, fontWeight: 600, color: warns ? 'warning.dark' : 'text.secondary' }}
    >
      {text}
    </Typography>
  );
}
