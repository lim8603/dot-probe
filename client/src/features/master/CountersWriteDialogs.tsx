import { useState, type ReactNode } from 'react';
import { Alert, Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Stack, TextField, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import type { components } from '../../api/types';
import PickField from '../../components/master/PickField';
import { newRequestId } from '../../lib/requestId';
import { partHeading } from './counterFormat';
import { countersWriteError, isAppliedNeedsCheck, isOutcomeUnknown, isRequestEnded } from './countersWriteError';
import { heldWrite, holdWrite, releaseWrite, type CountersWriteKind } from './heldCountersWrites';

type Counters = components['schemas']['RobotCountersView'];

/** The robot path each write is sent to, under `/robot-instances/{id}/counters/`. */
const WRITE_PATH: Record<CountersWriteKind, string> = {
  replace: 'part-replacements',
  baseline: 'baseline',
  restore: 'restore',
};

/**
 * The frame every write shares: what will happen, the fields, and one button that sends.
 *
 * The request id is minted when the frame opens and kept for every retry of the same write, so a
 * robot that carried the write out but whose answer was lost records it once. Changing the input
 * before a try, or after one surely refused, makes it another write under a new id.
 *
 * The request and its input are held in this browser before they are sent, so a page reloaded or
 * closed while the answer is awaited comes back to them. A failure that leaves it unknown whether
 * the robot carried the write out locks the fields to that request: reopening the window, even after
 * the browser restarts, sends it again. The hold goes only when the request's outcome is known (it
 * is answered, or its first try is surely refused) or the person deliberately starts a new one. A
 * later try surely refused (no fleet just now) says nothing of an earlier one that may have reached
 * the robot, so it lets nothing go, unless the server ended the request itself.
 */
function WriteFrame({
  robotId,
  kind,
  body,
  title,
  consequence,
  warning,
  submitLabel,
  ready,
  onDone,
  onClose,
  children,
}: {
  robotId: string;
  kind: CountersWriteKind;
  /** The input as it is sent, without the request id. */
  body: Record<string, unknown>;
  title: string;
  /** What the write changes, said before it is sent: it cannot be taken back. */
  consequence: string;
  /** A side effect worth stopping for, said above the fields. */
  warning?: string | null;
  submitLabel: string;
  ready: boolean;
  onDone: (counters: Counters) => void;
  onClose: () => void;
  /** The fields, told whether the input is locked to a request whose outcome is unknown. */
  children?: (form: { locked: boolean; changed: () => void }) => ReactNode;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const [held] = useState(() => heldWrite(robotId, kind));
  const [requestId, setRequestId] = useState(() => held?.requestId ?? newRequestId());
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const [unknown, setUnknown] = useState(held !== null);
  // Carried out, but a person has to check what came of it: nothing is left to send.
  const [toCheck, setToCheck] = useState<string | null>(null);

  const changed = () => {
    setRequestId(newRequestId());
    setFailure(null);
  };
  const startAnew = () => {
    releaseWrite(robotId, kind);
    changed();
    setUnknown(false);
  };

  const submit = async () => {
    setBusy(true);
    setFailure(null);
    holdWrite(robotId, kind, { requestId, body });
    try {
      const counters = await apiClient.post<Counters>(
        `/robot-instances/${encodeURIComponent(robotId)}/counters/${WRITE_PATH[kind]}`,
        { ...body, request_id: requestId },
      );
      releaseWrite(robotId, kind);
      onDone(counters);
    } catch (error) {
      if (isAppliedNeedsCheck(error)) {
        releaseWrite(robotId, kind);
        setUnknown(false);
        setToCheck(countersWriteError(t, error));
        return;
      }
      if (isRequestEnded(error)) {
        releaseWrite(robotId, kind);
        setUnknown(false);
        setRequestId(newRequestId());
        setFailure(countersWriteError(t, error));
        return;
      }
      const stillUnknown = unknown || isOutcomeUnknown(error);
      if (!stillUnknown) releaseWrite(robotId, kind);
      setFailure(countersWriteError(t, error));
      setUnknown(stillUnknown);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onClose={busy ? undefined : onClose} maxWidth="xs" fullWidth data-testid={`counters-${kind}-dialog`}>
      <DialogTitle>{title}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          <Typography variant="body2">{consequence}</Typography>
          {warning && (
            <Alert severity="warning" data-testid="counters-write-warning">
              {warning}
            </Alert>
          )}
          {children?.({ locked: unknown || toCheck !== null, changed })}
          {toCheck && (
            <Alert severity="warning" data-testid="counters-write-to-check">
              {toCheck}
            </Alert>
          )}
          {(failure || unknown) && (
            <Alert severity="error" data-testid="counters-write-failed">
              {failure}
              {unknown && <Box data-testid="counters-write-unknown">{t('robots.instances.counters.write.unknownOutcome')}</Box>}
            </Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        {unknown && (
          <Tooltip title={t('robots.instances.counters.write.newRequestHint')}>
            <Button variant="outlined" color="inherit" onClick={startAnew} disabled={busy} data-testid="counters-write-new-request">
              {t('robots.instances.counters.write.newRequest')}
            </Button>
          </Tooltip>
        )}
        <Box sx={{ flex: 1 }} />
        {toCheck ? (
          <Button variant="contained" onClick={onClose} data-testid="counters-write-close">
            {tc('action.close')}
          </Button>
        ) : (
          <>
            <Button variant="outlined" color="inherit" onClick={onClose} disabled={busy}>
              {tc('action.cancel')}
            </Button>
            <Button variant="contained" onClick={submit} disabled={!ready || busy} data-testid="counters-write-submit">
              {failure || unknown ? tc('error.retry') : submitLabel}
            </Button>
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}

/**
 * Records that one of a robot's parts was replaced: the robot starts that part's counters again from
 * zero and the server keeps who recorded it. Only the parts the robot reports are offered.
 */
export function PartReplacementDialog({
  robotId,
  parts,
  closesRestore,
  onDone,
  onClose,
}: {
  robotId: string;
  parts: Counters['parts'];
  /** The robot waits for its counters to be restored, which a recorded replacement rules out. */
  closesRestore: boolean;
  onDone: (counters: Counters, part: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  const [held] = useState(() => heldWrite(robotId, 'replace')?.body);
  const [part, setPart] = useState(() =>
    typeof held?.part === 'string' ? held.part : parts.length === 1 ? parts[0].name : '',
  );
  const [serial, setSerial] = useState(() => (typeof held?.serial === 'string' ? held.serial : ''));
  const word = (kind: 'brake' | 'contactor') => t(`robots.instances.counters.part.${kind}`);
  const picked = parts.find((p) => p.name === part);

  return (
    <WriteFrame
      robotId={robotId}
      kind="replace"
      body={{ part, serial: serial.trim() || null }}
      title={t('robots.instances.counters.write.replaceTitle')}
      consequence={t('robots.instances.counters.write.replaceConsequence')}
      warning={closesRestore ? t('robots.instances.counters.write.closesRestore') : null}
      submitLabel={t('robots.instances.counters.write.replaceSubmit')}
      ready={part !== ''}
      onDone={(counters) => onDone(counters, picked ? partHeading({ ...picked, serial: null }, word) : part)}
      onClose={onClose}
    >
      {({ locked, changed }) => (
        <>
          <PickField
            value={part}
            onChange={(name) => {
              setPart(name);
              changed();
            }}
            options={parts.map((p) => ({ id: p.name, label: partHeading(p, word) }))}
            name={t('robots.instances.counters.write.part')}
            label={t('robots.instances.counters.write.part')}
            required
            disabled={locked}
          />
          <TextField
            label={t('robots.instances.counters.write.newSerial')}
            value={serial}
            disabled={locked}
            onChange={(event) => {
              setSerial(event.target.value);
              changed();
            }}
          />
        </>
      )}
    </WriteFrame>
  );
}

/**
 * Makes the robot's values now its factory baseline, the "since delivery" its counters are read
 * against. Nothing is erased: the values before it are kept.
 */
export function BaselineDialog({
  robotId,
  closesRestore,
  onDone,
  onClose,
}: {
  robotId: string;
  /** The robot waits for its counters to be restored, which a baseline rules out. */
  closesRestore: boolean;
  onDone: (counters: Counters) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  return (
    <WriteFrame
      robotId={robotId}
      kind="baseline"
      body={{}}
      title={t('robots.instances.counters.write.baselineTitle')}
      consequence={t('robots.instances.counters.write.baselineConsequence')}
      warning={closesRestore ? t('robots.instances.counters.write.closesRestore') : null}
      submitLabel={t('robots.instances.counters.write.baselineSubmit')}
      ready
      onDone={onDone}
      onClose={onClose}
    />
  );
}

/**
 * Gives a robot whose controller was replaced the counters the server held before: the robot adds
 * them to what its new controller has counted. The robot takes it once. See ADR-091.
 */
export function RestoreDialog({
  robotId,
  previousUnknown,
  onDone,
  onClose,
}: {
  robotId: string;
  /** An earlier restore's result is not known, so what that controller counted may be missing. */
  previousUnknown: boolean;
  onDone: (counters: Counters) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  return (
    <WriteFrame
      robotId={robotId}
      kind="restore"
      body={{}}
      title={t('robots.instances.counters.write.restoreTitle')}
      consequence={t('robots.instances.counters.write.restoreConsequence')}
      warning={previousUnknown ? t('robots.instances.counters.write.previousRestoreUnknown') : null}
      submitLabel={t('robots.instances.counters.write.restoreSubmit')}
      ready
      onDone={onDone}
      onClose={onClose}
    />
  );
}
