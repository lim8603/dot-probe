import { useState, type ReactNode } from 'react';
import { Alert, Button, Dialog, DialogActions, DialogContent, DialogTitle, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import type { components } from '../../api/types';
import PickField from '../../components/master/PickField';
import { newRequestId } from '../../lib/requestId';
import { partHeading } from './counterFormat';
import { countersWriteError } from './countersWriteError';

type Counters = components['schemas']['RobotCountersView'];
/**
 * The frame both writes share: what will happen, the fields, and one button that sends.
 *
 * The request id is minted when the frame opens and kept for every retry of the same write, so a
 * robot that carried the write out but whose answer was lost records it once. Changing the input
 * makes it another write, under a new id (`resetId`).
 */
function WriteFrame({
  title,
  consequence,
  submitLabel,
  ready,
  send,
  onDone,
  onClose,
  children,
  testId,
}: {
  title: string;
  /** What the write changes, said before it is sent: it cannot be taken back. */
  consequence: string;
  submitLabel: string;
  ready: boolean;
  send: (requestId: string) => Promise<Counters>;
  onDone: (counters: Counters) => void;
  onClose: () => void;
  children?: (resetId: () => void) => ReactNode;
  testId: string;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const [requestId, setRequestId] = useState(newRequestId);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
  const resetId = () => {
    setRequestId(newRequestId());
    setFailure(null);
  };

  const submit = async () => {
    setBusy(true);
    setFailure(null);
    try {
      onDone(await send(requestId));
    } catch (error) {
      setFailure(countersWriteError(t, error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onClose={busy ? undefined : onClose} maxWidth="xs" fullWidth data-testid={testId}>
      <DialogTitle>{title}</DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          <Typography variant="body2">{consequence}</Typography>
          {children?.(resetId)}
          {failure && (
            <Alert severity="error" data-testid="counters-write-failed">
              {failure}
            </Alert>
          )}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button variant="outlined" color="inherit" onClick={onClose} disabled={busy}>
          {tc('action.cancel')}
        </Button>
        <Button variant="contained" onClick={submit} disabled={!ready || busy} data-testid="counters-write-submit">
          {failure ? tc('error.retry') : submitLabel}
        </Button>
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
  onDone,
  onClose,
}: {
  robotId: string;
  parts: Counters['parts'];
  onDone: (counters: Counters, part: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  const [part, setPart] = useState(parts.length === 1 ? parts[0].name : '');
  const [serial, setSerial] = useState('');
  const word = (kind: 'brake' | 'contactor') => t(`robots.instances.counters.part.${kind}`);
  const picked = parts.find((p) => p.name === part);

  return (
    <WriteFrame
      testId="counters-replace-dialog"
      title={t('robots.instances.counters.write.replaceTitle')}
      consequence={t('robots.instances.counters.write.replaceConsequence')}
      submitLabel={t('robots.instances.counters.write.replaceSubmit')}
      ready={part !== ''}
      send={(requestId) =>
        apiClient.post<Counters>(`/robot-instances/${encodeURIComponent(robotId)}/counters/part-replacements`, {
          part,
          serial: serial.trim() || null,
          request_id: requestId,
        })
      }
      onDone={(counters) => onDone(counters, picked ? partHeading({ ...picked, serial: null }, word) : part)}
      onClose={onClose}
    >
      {(resetId) => (
        <>
          <PickField
            value={part}
            onChange={(name) => {
              setPart(name);
              resetId();
            }}
            options={parts.map((p) => ({ id: p.name, label: partHeading(p, word) }))}
            name={t('robots.instances.counters.write.part')}
            label={t('robots.instances.counters.write.part')}
            required
          />
          <TextField
            label={t('robots.instances.counters.write.newSerial')}
            value={serial}
            onChange={(event) => {
              setSerial(event.target.value);
              resetId();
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
  onDone,
  onClose,
}: {
  robotId: string;
  onDone: (counters: Counters) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  return (
    <WriteFrame
      testId="counters-baseline-dialog"
      title={t('robots.instances.counters.write.baselineTitle')}
      consequence={t('robots.instances.counters.write.baselineConsequence')}
      submitLabel={t('robots.instances.counters.write.baselineSubmit')}
      ready
      send={(requestId) =>
        apiClient.post<Counters>(`/robot-instances/${encodeURIComponent(robotId)}/counters/baseline`, {
          request_id: requestId,
        })
      }
      onDone={onDone}
      onClose={onClose}
    />
  );
}
