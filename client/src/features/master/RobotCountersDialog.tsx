import { useEffect, useState } from 'react';
import { Alert, Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Stack, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import type { components } from '../../api/types';
import EmptyState from '../../components/EmptyState';
import { Check, Info } from '../../components/icons';
import { CardRow, CardValue } from '../../components/master/CardRow';
import HintLabel from '../../components/master/HintLabel';
import { formatDateTime } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { usePermission } from '../auth/usePermission';
import { counterAmount, groupCounters, partHeading } from './counterFormat';
import { BaselineDialog, PartReplacementDialog, RestoreDialog } from './CountersWriteDialogs';
import { restoreFacts } from './restoreFacts';

type Counters = components['schemas']['RobotCountersView'];
type CounterValue = components['schemas']['CounterValue'];

/** One titled block of counter rows. */
function Block({ title, rows }: { title: string; rows: CounterValue[] }) {
  const { t, i18n } = useTranslation('solution');
  return (
    <Box component="section" aria-label={title} sx={{ breakInside: 'avoid', mb: 2 }}>
      <Typography component="h3" sx={{ fontSize: fs.label, fontWeight: 700, mb: 0.5 }}>
        {title}
      </Typography>
      {rows.map((row) => {
        const name = t(`robots.instances.counters.item.${row.item}`, { defaultValue: row.item });
        const amount = counterAmount(row, i18n.language);
        return (
          <CardRow
            key={row.item}
            labelWidth={140}
            testId={`counter-${row.item}`}
            label={
              // A distance counted from the commanded speed is not one an encoder measured.
              row.source === 'commanded_velocity' ? (
                <HintLabel label={name} hint={t('robots.instances.counters.commandedHint')} />
              ) : (
                name
              )
            }
          >
            <CardValue dim={false}>{t(`robots.instances.counters.amount.${amount.key}`, { ...amount.values, defaultValue: '' })}</CardValue>
          </CardRow>
        );
      })}
    </Box>
  );
}

/**
 * The earlier restores a later one overlapped, counted: a request id is not something a person reads,
 * and what those controllers counted is for a person to check in their record.
 */
function OverlappedRestores({ count }: { count: number }) {
  const { t } = useTranslation('solution');
  return <Box data-testid="counters-overlapped-restores">{t('robots.instances.counters.chain.overlappedRestores', { count })}</Box>;
}

/** Earlier restore requests whose result is not known yet. */
function UnknownRestores({ count }: { count: number }) {
  const { t } = useTranslation('solution');
  return <Box data-testid="counters-unknown-restores">{t('robots.instances.counters.chain.unknownRestores', { count })}</Box>;
}

/**
 * Whether the rows this copy was built from hang together; words and a shape, never colour alone.
 * A record that waits for a restore which cannot go just now says why.
 */
function Chain({ counters }: { counters: Counters }) {
  const { t } = useTranslation('solution');
  if (counters.chain === 'mismatch') {
    const code = counters.mismatch_reason ?? '';
    const facts = restoreFacts(counters);
    return (
      <Alert severity="warning" data-testid="counters-mismatch" sx={{ mb: 2 }}>
        {counters.restorable || facts.blocked
          ? t('robots.instances.counters.chain.restorable')
          : t('robots.instances.counters.chain.mismatch', {
              reason: t(`robots.instances.counters.chain.reason.${code}`, { defaultValue: code }),
            })}
        {facts.blocked && (
          <Box data-testid="counters-restore-blocked">{t(`robots.instances.counters.write.restoreBlocked.${facts.blocked}`)}</Box>
        )}
        {facts.overlapped.length > 0 && <OverlappedRestores count={facts.overlapped.length} />}
        {facts.unknownRestores > 0 && <UnknownRestores count={facts.unknownRestores} />}
      </Alert>
    );
  }
  if (!counters.chain) return null;
  const verified = counters.chain === 'verified';
  const words = (
    <Stack direction="row" alignItems="center" spacing={0.5} data-testid="counters-chain" sx={{ color: 'text.secondary' }}>
      {verified ? <Check sx={{ fontSize: 14 }} /> : <Info sx={{ fontSize: 14 }} />}
      <Typography variant="caption">
        {t(`robots.instances.counters.chain.${counters.chain}`, { defaultValue: counters.chain })}
      </Typography>
    </Stack>
  );
  return verified ? words : <Tooltip title={t('robots.instances.counters.chain.unverifiedHint')}>{words}</Tooltip>;
}

/**
 * Why an unchecked chain cannot be completed, in plain view rather than in a tooltip: it lasts, so a
 * person reading the record has to see it. A reason this console does not know reads as named.
 */
function UnverifiedReason({ counters }: { counters: Counters }) {
  const { t } = useTranslation('solution');
  const code = counters.chain === 'unverified' ? counters.unverified_reason : null;
  if (!code) return null;
  return (
    <Typography variant="caption" component="p" color="text.secondary" data-testid="counters-unverified-reason" sx={{ mt: -1, mb: 1.5 }}>
      {t(`robots.instances.counters.chain.unverifiedReason.${code}`, { defaultValue: code })}
    </Typography>
  );
}

/**
 * A robot's lifetime counters as the server holds them. A robot that never reported has none, which
 * is shown as such rather than as zeros. Mount it per robot: it reads once on opening and on a retry.
 *
 * Three writes start here, each shown only to the roles the server lets through: recording a part
 * replacement and restoring the counters of a replaced controller (manager and above), and setting
 * the factory baseline (developer). All need a robot that has reported, and the counters a write
 * answers with replace the ones shown.
 *
 * Restoring is open only while the robot waits for it (`restorable`): a new controller that started
 * its record over. A replacement or a baseline recorded first ends that wait, so their windows say
 * so while it lasts. A robot that waits but cannot be restored just now (not connected, or software
 * that does not know a restore aimed at its controller) still shows the wait, with the reason.
 */
export default function RobotCountersDialog({
  robot,
  onClose,
}: {
  robot: { id: string; serial_number: string };
  onClose: () => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const [counters, setCounters] = useState<Counters | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [writing, setWriting] = useState<'replace' | 'baseline' | 'restore' | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const canReplace = usePermission('robot:counters:replacePart');
  const canBaseline = usePermission('robot:counters:baseline');
  const canRestore = usePermission('robot:counters:restore');

  useEffect(() => {
    const controller = new AbortController();
    apiClient
      .get<Counters>(`/robot-instances/${encodeURIComponent(robot.id)}/counters`, { signal: controller.signal })
      .then((read) => {
        setCounters(read);
        setFailure(null);
      })
      .catch((error: unknown) => {
        if (!controller.signal.aborted) setFailure(error instanceof Error ? error.message : String(error));
      });
    return () => controller.abort();
  }, [robot.id, attempt]);

  const reported = typeof counters?.reported === 'object' ? counters.reported : null;
  const facts = counters ? restoreFacts(counters) : null;
  // Read again on closing a write: one left for a person to check changed the record before it was refused.
  const closeWrite = () => {
    setWriting(null);
    setAttempt((n) => n + 1);
  };
  const title = t('robots.instances.counters.title', { serial: robot.serial_number });

  return (
    <Dialog open onClose={onClose} maxWidth="md" fullWidth>
      <DialogTitle>{title}</DialogTitle>
      <DialogContent dividers sx={{ minHeight: 240 }}>
        {failure !== null ? (
          <Alert
            severity="error"
            data-testid="counters-failed"
            action={
              <Button color="inherit" size="small" onClick={() => setAttempt((n) => n + 1)}>
                {tc('error.retry')}
              </Button>
            }
          >
            {tc('crud.failed', { detail: failure })}
          </Alert>
        ) : !counters ? (
          <EmptyState variant="line" title={t('robots.instances.counters.loading')} />
        ) : !reported ? (
          // A robot whose first row was refused has none yet, but the refusal is said all the same.
          <>
            <Chain counters={counters} />
            <EmptyState variant="line" title={t('robots.instances.counters.none')} />
          </>
        ) : (
          <>
            {notice && (
              <Alert severity="success" role="status" data-testid="counters-write-done" onClose={() => setNotice(null)} sx={{ mb: 1.5 }}>
                {notice}
              </Alert>
            )}
            <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ mb: 1.5 }}>
              <Typography variant="caption" color="text.secondary">
                {t('robots.instances.counters.received', { when: formatDateTime(reported.received_at) })}
              </Typography>
              {counters.chain !== 'mismatch' && <Chain counters={counters} />}
            </Stack>
            <UnverifiedReason counters={counters} />
            {counters.chain === 'mismatch' && <Chain counters={counters} />}
            {counters.chain !== 'mismatch' && facts && facts.unknownRestores > 0 && (
              <Alert severity="warning" sx={{ mb: 2 }}>
                <UnknownRestores count={facts.unknownRestores} />
              </Alert>
            )}
            {/* Columns rather than a long list: the whole record reads without scrolling. */}
            <Box sx={{ columnCount: { xs: 1, md: 2 }, columnGap: 4 }}>
              {groupCounters(counters.robot).map(({ group, rows }) => (
                <Block key={group} title={t(`robots.instances.counters.group.${group}`)} rows={rows} />
              ))}
              {counters.parts.map((part) => (
                <Block
                  key={`${part.name}:${part.serial ?? ''}`}
                  title={partHeading(part, (kind) => t(`robots.instances.counters.part.${kind}`))}
                  rows={part.values}
                />
              ))}
            </Box>
          </>
        )}
      </DialogContent>
      <DialogActions>
        {reported && canReplace && counters && counters.parts.length > 0 && (
          <Button variant="outlined" color="inherit" onClick={() => setWriting('replace')} data-testid="counters-replace">
            {t('robots.instances.counters.write.replace')}
          </Button>
        )}
        {reported && canRestore && counters && (
          <Tooltip
            title={
              counters.restorable
                ? ''
                : facts?.blocked
                  ? t(`robots.instances.counters.write.restoreBlocked.${facts.blocked}`)
                  : t('robots.instances.counters.write.restoreUnavailable')
            }
          >
            <span>
              <Button
                variant="outlined"
                color="inherit"
                onClick={() => setWriting('restore')}
                disabled={!counters.restorable}
                data-testid="counters-restore"
              >
                {t('robots.instances.counters.write.restore')}
              </Button>
            </span>
          </Tooltip>
        )}
        {reported && canBaseline && (
          <Button variant="outlined" color="inherit" onClick={() => setWriting('baseline')} data-testid="counters-baseline">
            {t('robots.instances.counters.write.baseline')}
          </Button>
        )}
        <Box sx={{ flex: 1 }} />
        <Button variant="outlined" color="inherit" onClick={onClose}>
          {tc('action.close')}
        </Button>
      </DialogActions>
      {writing === 'replace' && counters && (
        <PartReplacementDialog
          robotId={robot.id}
          parts={counters.parts}
          closesRestore={counters.restorable}
          onClose={closeWrite}
          onDone={(next, part) => {
            setCounters(next);
            setWriting(null);
            setNotice(t('robots.instances.counters.write.replaced', { part }));
          }}
        />
      )}
      {writing === 'baseline' && counters && (
        <BaselineDialog
          robotId={robot.id}
          closesRestore={counters.restorable}
          onClose={closeWrite}
          onDone={(next) => {
            setCounters(next);
            setWriting(null);
            setNotice(t('robots.instances.counters.write.baselineSet'));
          }}
        />
      )}
      {writing === 'restore' && (
        <RestoreDialog
          robotId={robot.id}
          previousUnknown={facts?.previousUnknown ?? false}
          onClose={closeWrite}
          onDone={(next) => {
            setCounters(next);
            setWriting(null);
            setNotice(t('robots.instances.counters.write.restored'));
          }}
        />
      )}
    </Dialog>
  );
}
