import { useRef, useState } from 'react';
import { Alert, Box, Button, ButtonBase, Popover, Stack, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';
import { ExpandMore as OpenIcon, WarningAmber as WarningAmberIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { usePermission } from '../auth/usePermission';
import { useUserName } from '../auth/userNames';
import { stopActor, stopCause } from './alarmText';
import { STANDING_GROUPS, estopStage, standingByGroup, type EstopLive, type EstopStage, type EstopStop } from './estop';
import { localClockFrom } from './fleetRewind';

export interface EstopStatusProps {
  /** `null` = the fleet has not read its stored stops yet; `undefined` = it sends none. */
  estop: EstopLive | null | undefined;
  /** The fleet's wall clock, which the stop's times are of. */
  nowMs: number;
  robotName: (robotId: string) => string;
  onSelectRobot: (robotId: string) => void;
  /** Lets go of one stop, or of all when none is named. */
  onRelease: (stopId?: string) => Promise<void>;
  onResume: () => Promise<void>;
}

/** What the person is asked before it is sent. */
type Asked = { act: 'release'; stopId?: string } | { act: 'resume' };

/** The bar's cell, pressed or not. */
const CELL_SX = {
  display: 'inline-flex',
  alignItems: 'center',
  flex: 'none',
  height: 34,
  px: 1.25,
  gap: 0.75,
  borderRadius: 1.5,
  border: 1,
  fontSize: fs.label,
  fontWeight: 700,
  whiteSpace: 'nowrap',
  fontVariantNumeric: 'tabular-nums',
} as const;

/** Filled only while the whole fleet is stopped: a robot alone, or a release under way, is less. */
const TONE_SX: Record<EstopStage, object> = {
  engaged: { borderColor: 'error.main', bgcolor: 'error.main', color: 'error.contrastText' },
  robots: { borderColor: 'error.main', color: 'probe.errorText' },
  released: { borderColor: 'warning.main', color: 'probe.warningText' },
  resuming: { borderColor: 'warning.main', color: 'probe.warningText' },
  unread: { borderColor: 'warning.main', borderStyle: 'dashed', color: 'probe.warningText' },
};

/**
 * The fleet's emergency stop, as one cell beside the standing alarms in the head bar. Pressed, it opens
 * the rest over the map: which stops hold, which robots still stand, and the two ways on. The bar's
 * height is there anyway, so a stop never moves the map under a person working on it.
 *
 * Ending a stop takes two acts, because the fleet cannot see whether a person stands beside a robot:
 * releasing lets go of the stop and moves nobody, resuming lets every robot set off when it finds it
 * safe. Both buttons stay in view until the second is pressed, the one that is not next disabled with
 * why; after it nothing is left to press. A robot's own stop may still be in force by then: the others
 * go on without it, and its line keeps a release of its own. Everyone reads it; the buttons are an
 * administrator's. See ADR-088.
 */
export default function EstopStatus({ estop, nowMs, robotName, onSelectRobot, onRelease, onResume }: EstopStatusProps) {
  const { t } = useTranslation('fleet');
  const allowed = usePermission('fleet:releaseEstop');
  const cellRef = useRef<HTMLButtonElement | null>(null);
  const [open, setOpen] = useState(false);
  const [asked, setAsked] = useState<Asked | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const stage = estopStage(estop);
  if (stage === null) return null;
  if (!estop) {
    return (
      <Tooltip title={t('estopStatus.unreadWhy')}>
        <Box data-estop-status={stage} role="status" sx={{ ...CELL_SX, ...TONE_SX[stage] }}>
          <WarningAmberIcon sx={{ fontSize: 16 }} />
          {t('estopStatus.stage.unread')}
        </Box>
      </Tooltip>
    );
  }
  const engaged = estop.phase === 'engaged';
  const resuming = estop.phase === 'resuming';
  const left = estop.stops.length;
  const standing = standingByGroup(engaged ? [] : estop.standing);
  const ask = (next: Asked) => {
    setError(null);
    setAsked(next);
  };
  const pick = (robotId: string) => {
    setOpen(false);
    onSelectRobot(robotId);
  };
  const resumeBlocked = engaged ? t('estopStatus.releaseFirst') : '';

  return (
    <>
      <ButtonBase
        ref={cellRef}
        data-estop-status={stage}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(true)}
        sx={{ ...FOCUS_RING, ...CELL_SX, ...TONE_SX[stage] }}
      >
        <WarningAmberIcon sx={{ fontSize: 16 }} />
        {t(`estopStatus.stage.${stage}`, { count: resuming ? estop.standing.length : left })}
        <OpenIcon sx={{ fontSize: 16 }} />
      </ButtonBase>
      <Popover
        open={open}
        anchorEl={() => cellRef.current}
        onClose={() => setOpen(false)}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'left' }}
        slotProps={{ paper: { 'data-estop-panel': true, sx: { mt: 0.75, width: 400, maxWidth: 'calc(100vw - 32px)' } } as object }}
      >
        <Stack spacing={1} sx={{ p: 1.5 }}>
          {!engaged && (
            <Act
              act={t(resuming ? 'estopStatus.resumedAct' : 'estopStatus.releasedAct')}
              who={resuming ? estop.resumed_by : estop.released_by}
              atMs={resuming ? estop.resumed_ms : estop.released_ms}
              nowMs={nowMs}
            />
          )}
          {left > 0 && (
            <Stack sx={{ maxHeight: 200, overflowY: 'auto' }}>
              {estop.stops.map((stop) => (
                <StopLine
                  key={stop.id}
                  stop={stop}
                  nowMs={nowMs}
                  robotName={robotName}
                  onSelectRobot={pick}
                  onRelease={allowed && (left > 1 || !engaged) ? () => ask({ act: 'release', stopId: stop.id }) : undefined}
                />
              ))}
            </Stack>
          )}
          {STANDING_GROUPS.some((group) => standing[group].length > 0) && (
            <Stack spacing={1} sx={{ maxHeight: 280, overflowY: 'auto' }}>
              {STANDING_GROUPS.filter((group) => standing[group].length > 0).map((group) => (
                <Box key={group} data-standing={group}>
                  <Typography sx={{ fontSize: fs.help, fontWeight: 700, color: 'text.secondary' }}>
                    {t(`estopStatus.group.${group}`, { count: standing[group].length })}
                  </Typography>
                  {standing[group].map(({ robotId, reason }) => (
                    <Stack
                      key={robotId}
                      direction="row"
                      alignItems="center"
                      {...buttonProps(() => pick(robotId))}
                      sx={{ ...FOCUS_RING, minHeight: 28, gap: 1, cursor: 'pointer', borderRadius: 1, '&:hover': { bgcolor: 'action.hover' } }}
                    >
                      <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 700, minWidth: 0 }}>
                        {robotName(robotId)}
                      </Typography>
                      <Typography noWrap sx={{ fontSize: fs.caption, color: 'text.secondary', ml: 'auto', flex: 'none' }}>
                        {t(`estopStatus.reason.${reason ?? 'unsaid'}`)}
                      </Typography>
                    </Stack>
                  ))}
                </Box>
              ))}
            </Stack>
          )}
          {resuming ? null : allowed ? (
            <Stack direction="row" spacing={1}>
              {/* Released with a robot's own stop left, that stop's line releases it. */}
              {(engaged || left === 0) && (
                <Tooltip title={engaged ? '' : t('estopStatus.nothingToRelease')}>
                  <span style={{ flex: 1 }}>
                    <Button
                      fullWidth
                      variant={engaged ? 'contained' : 'outlined'}
                      color={engaged ? 'error' : 'inherit'}
                      disabled={!engaged}
                      data-estop-release
                      onClick={() => ask({ act: 'release' })}
                    >
                      {t(left > 1 ? 'estopStatus.releaseAll' : 'estopStatus.release')}
                    </Button>
                  </span>
                </Tooltip>
              )}
              <Tooltip title={resumeBlocked}>
                <span style={{ flex: 1 }}>
                  <Button
                    fullWidth
                    variant={resumeBlocked ? 'outlined' : 'contained'}
                    color={resumeBlocked ? 'inherit' : 'primary'}
                    disabled={resumeBlocked !== ''}
                    data-estop-resume
                    onClick={() => ask({ act: 'resume' })}
                  >
                    {t('estopStatus.resume')}
                  </Button>
                </span>
              </Tooltip>
            </Stack>
          ) : (
            <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('estopStatus.byAdministrator')}</Typography>
          )}
        </Stack>
      </Popover>
      {asked && (
        <FormDialogFrame
          open
          narrow
          title={t(asked.act === 'resume' ? 'estopStatus.resume' : 'estopStatus.release')}
          onSubmit={(e) => {
            e.preventDefault();
            setBusy(true);
            setError(null);
            (asked.act === 'resume' ? onResume() : onRelease(asked.stopId))
              .then(() => setAsked(null))
              .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
              .finally(() => setBusy(false));
          }}
          onClose={() => setAsked(null)}
          busy={busy}
          submitLabel={t(asked.act === 'resume' ? 'estopStatus.resume' : 'estopStatus.release')}
          banner={
            error ? (
              <Alert severity="error" sx={{ mb: 2 }}>
                {t('estopStatus.failed', { reason: error })}
              </Alert>
            ) : undefined
          }
        >
          <Typography sx={{ fontSize: fs.body }}>
            {t(asked.act === 'resume' ? 'estopStatus.resumeLine' : 'estopStatus.releaseLine')}
          </Typography>
          {asked.act === 'resume' && left > 0 && (
            <Typography data-estop-stays sx={{ fontSize: fs.body, color: 'text.secondary' }}>
              {t('estopStatus.resumeExcept', { count: left })}
            </Typography>
          )}
        </FormDialogFrame>
      )}
    </>
  );
}

/** One stop: what it holds, who set it, why and when. */
function StopLine({
  stop,
  nowMs,
  robotName,
  onSelectRobot,
  onRelease,
}: {
  stop: EstopStop;
  nowMs: number;
  robotName: (robotId: string) => string;
  onSelectRobot: (robotId: string) => void;
  onRelease?: () => void;
}) {
  const { t } = useTranslation('fleet');
  const person = useUserName(stop.by.kind === 'person' ? (stop.by.sub ?? null) : null);
  const robotId = stop.scope === 'robot' ? (stop.robot_id ?? null) : null;
  const actor = person ?? stopActor(t, stop.by.kind);
  return (
    <Stack direction="row" data-estop-stop={stop.id} alignItems="center" sx={{ gap: 1, minHeight: 40, flex: 'none' }}>
      <Box sx={{ minWidth: 0, flex: 1 }}>
        <Box
          component="span"
          {...buttonProps(robotId ? () => onSelectRobot(robotId) : undefined)}
          sx={{ ...FOCUS_RING, fontSize: fs.caption, fontWeight: 700, cursor: robotId ? 'pointer' : 'default' }}
        >
          {robotId ? robotName(robotId) : t('estopStatus.wholeFleet')}
        </Box>
        <Typography noWrap sx={{ fontSize: fs.help, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }}>
          {[stopCause(t, stop.cause), actor, localClockFrom(stop.since_ms, nowMs)].join(' · ')}
        </Typography>
      </Box>
      {onRelease && (
        <Button size="small" color="inherit" variant="outlined" onClick={onRelease} sx={{ flex: 'none' }}>
          {t('estopStatus.releaseOne')}
        </Button>
      )}
    </Stack>
  );
}

/** Who took the last step and when; nothing while neither is known. */
function Act({ act, who, atMs, nowMs }: { act: string; who?: string | null; atMs?: number | null; nowMs: number }) {
  const { t } = useTranslation('fleet');
  const name = useUserName(who ?? null);
  const words = [
    who ? (name === undefined ? null : (name ?? t('popup.unknownUser'))) : null,
    typeof atMs === 'number' ? localClockFrom(atMs, nowMs) : null,
  ].filter(Boolean);
  if (words.length === 0) return null;
  return (
    <Typography sx={{ fontSize: fs.help, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }}>
      {[act, ...words].join(' · ')}
    </Typography>
  );
}
