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
import {
  STANDING_GROUPS,
  estopStage,
  standingByGroup,
  type EstopLive,
  type EstopStage,
  type EstopStop,
  type StandingGroup,
  type UnansweredRobot,
} from './estop';
import { fleetFailureOf } from './fleetRest';
import { localClockFrom } from './fleetRewind';

export interface EstopStatusProps {
  /** `null` = the fleet has not read its stored stops yet; `undefined` = it sends none. */
  estop: EstopLive | null | undefined;
  /** No frame comes from the fleet, so `estop` is what held when the last one did. */
  stale: boolean;
  /** Robots a stop holds that have not said that they stand. */
  unanswered: readonly UnansweredRobot[];
  /** The fleet's wall clock, which the stop's times are of. */
  nowMs: number;
  robotName: (robotId: string) => string;
  onSelectRobot: (robotId: string) => void;
  /** Lets go of these stops. */
  onRelease: (stopIds: string[]) => Promise<void>;
  onResume: () => Promise<void>;
}

/** What the person is asked before it is sent; a release holds the stops on screen when it was pressed. */
type Asked = { act: 'release'; stops: EstopStop[] } | { act: 'resume' };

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
 * What held before contact was lost: never filled, whatever it was. The connection line then stands
 * beside it, so it is kept short; its panel holds the rest.
 */
const STALE_SX = { borderColor: 'text.secondary', borderStyle: 'dashed', color: 'text.secondary', maxWidth: 300 } as const;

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
 *
 * A stop the fleet took is not yet a robot that stands, so those that have not said so are named
 * first, as someone has to go to them. Out of contact the cell says that it tells of before, and
 * neither act can be taken on what is not seen.
 */
export default function EstopStatus({ estop, ...rest }: EstopStatusProps) {
  const { t } = useTranslation('fleet');
  if (estopStage(estop) === null) return null;
  // A component of its own, so that a panel or a question open when the stops stopped being read does
  // not come back by itself.
  if (estop) return <ReadStops estop={estop} {...rest} />;
  const words = t('estopStatus.stage.unread');
  return (
    <Tooltip title={t(rest.stale ? 'estopStatus.staleWhy' : 'estopStatus.unreadWhy')}>
      <Box data-estop-status="unread" role="status" sx={{ ...CELL_SX, ...(rest.stale ? STALE_SX : TONE_SX.unread) }}>
        <WarningAmberIcon sx={{ fontSize: 16 }} />
        {rest.stale ? t('estopStatus.stageStale', { stage: words }) : words}
      </Box>
    </Tooltip>
  );
}

/** The cell and its panel for stops the fleet has read. */
function ReadStops({
  estop,
  stale,
  unanswered,
  nowMs,
  robotName,
  onSelectRobot,
  onRelease,
  onResume,
}: Omit<EstopStatusProps, 'estop'> & { estop: EstopLive }) {
  const { t } = useTranslation('fleet');
  const allowed = usePermission('fleet:releaseEstop');
  const cellRef = useRef<HTMLButtonElement | null>(null);
  const [open, setOpen] = useState(false);
  const [asked, setAsked] = useState<Asked | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const stage = estopStage(estop);
  if (stage === null) return null;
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
  const staleWhy = stale ? t('estopStatus.staleWhy') : '';
  const resumeBlocked = staleWhy || (engaged ? t('estopStatus.releaseFirst') : '');
  // A robot's own stop outlasts the release and the resume of the others, so it is told beside them.
  const own = !engaged && left > 0;
  const stageWords = t(`estopStatus.stage.${stage}`, { count: resuming ? estop.standing.length : left });
  const words = [
    stageWords,
    own ? t('estopStatus.stage.robots', { count: left }) : null,
    unanswered.length > 0 ? t('estopStatus.unanswered', { count: unanswered.length }) : null,
  ]
    .filter(Boolean)
    .join(' · ');
  const nameOf = (stop: EstopStop) =>
    stop.scope === 'robot' && stop.robot_id ? robotName(stop.robot_id) : t('estopStatus.wholeFleet');
  const send = async (act: Asked) => {
    if (act.act === 'resume') return onResume();
    // Those let go of since the question was asked, by a first try or by someone else, need no more.
    const inForce = act.stops.filter((stop) => estop.stops.some((s) => s.id === stop.id));
    return onRelease(inForce.map((stop) => stop.id));
  };

  return (
    <>
      <ButtonBase
        ref={cellRef}
        data-estop-status={stage}
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(true)}
        sx={{ ...FOCUS_RING, ...CELL_SX, ...(stale ? STALE_SX : TONE_SX[own ? 'robots' : stage]) }}
      >
        <WarningAmberIcon sx={{ fontSize: 16 }} />
        <Box component="span" sx={{ minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis' }}>
          {stale ? t('estopStatus.stageStale', { stage: stageWords }) : words}
        </Box>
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
          {stale && (
            <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.warningText' }}>{staleWhy}</Typography>
          )}
          {unanswered.length > 0 && (
            <RobotGroup
              group="unanswered"
              urgent
              robots={unanswered.map(({ robotId, offline }) => ({
                robotId,
                why: t(offline ? 'estopStatus.reason.offline' : 'estopStatus.notSaid'),
              }))}
              robotName={robotName}
              onSelectRobot={pick}
            />
          )}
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
                  onRelease={allowed && (left > 1 || !engaged) ? () => ask({ act: 'release', stops: [stop] }) : undefined}
                  blocked={staleWhy}
                />
              ))}
            </Stack>
          )}
          {STANDING_GROUPS.some((group) => standing[group].length > 0) && (
            <Stack spacing={1} sx={{ maxHeight: 280, overflowY: 'auto' }}>
              {STANDING_GROUPS.filter((group) => standing[group].length > 0).map((group) => (
                <RobotGroup
                  key={group}
                  group={group}
                  robots={standing[group].map(({ robotId, reason }) => ({
                    robotId,
                    why: t(`estopStatus.reason.${reason ?? 'unsaid'}`),
                  }))}
                  robotName={robotName}
                  onSelectRobot={pick}
                />
              ))}
            </Stack>
          )}
          {resuming ? (
            left > 0 && !allowed && <ByAdministrator />
          ) : allowed ? (
            <Stack direction="row" spacing={1}>
              {/* Released with a robot's own stop left, that stop's line releases it. */}
              {(engaged || left === 0) && (
                <Tooltip title={staleWhy || (engaged ? '' : t('estopStatus.nothingToRelease'))}>
                  <span style={{ flex: 1 }}>
                    <Button
                      fullWidth
                      variant={engaged ? 'contained' : 'outlined'}
                      color={engaged ? 'error' : 'inherit'}
                      disabled={!engaged || stale}
                      data-estop-release
                      onClick={() => ask({ act: 'release', stops: estop.stops })}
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
            <ByAdministrator />
          )}
        </Stack>
      </Popover>
      {asked && (
        <FormDialogFrame
          open
          narrow
          title={t(asked.act === 'resume' ? 'estopStatus.resume' : 'estopStatus.release')}
          subtitle={asked.act === 'release' ? asked.stops.map(nameOf).join(' · ') : undefined}
          onSubmit={(e) => {
            e.preventDefault();
            setBusy(true);
            setError(null);
            send(asked)
              .then(() => setAsked(null))
              .catch((err: unknown) => {
                const failure = fleetFailureOf(err);
                setError(
                  failure.kind === 'refused'
                    ? t('estopStatus.failed', { reason: failure.detail })
                    : t('estopStatus.noAnswer'),
                );
              })
              .finally(() => setBusy(false));
          }}
          onClose={() => setAsked(null)}
          busy={busy}
          submitDisabled={stale}
          submitWhy={staleWhy}
          submitLabel={t(asked.act === 'resume' ? 'estopStatus.resume' : 'estopStatus.release')}
          banner={
            error ? (
              <Alert severity="error" sx={{ mb: 2 }}>
                {error}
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

/** Said in place of the buttons to who may not press them. */
function ByAdministrator() {
  const { t } = useTranslation('fleet');
  return <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('estopStatus.byAdministrator')}</Typography>;
}

/** Robots under one heading, each with why; pressed, one is picked on the map. */
function RobotGroup({
  group,
  urgent = false,
  robots,
  robotName,
  onSelectRobot,
}: {
  group: 'unanswered' | StandingGroup;
  urgent?: boolean;
  robots: readonly { robotId: string; why: string }[];
  robotName: (robotId: string) => string;
  onSelectRobot: (robotId: string) => void;
}) {
  const { t } = useTranslation('fleet');
  return (
    <Box data-standing={group} sx={urgent ? { maxHeight: 200, overflowY: 'auto' } : undefined}>
      <Typography sx={{ fontSize: fs.help, fontWeight: 700, color: urgent ? 'probe.errorText' : 'text.secondary' }}>
        {t(`estopStatus.group.${group}`, { count: robots.length })}
      </Typography>
      {robots.map(({ robotId, why }) => (
        <Stack
          key={robotId}
          direction="row"
          alignItems="center"
          {...buttonProps(() => onSelectRobot(robotId))}
          sx={{ ...FOCUS_RING, minHeight: 28, gap: 1, cursor: 'pointer', borderRadius: 1, '&:hover': { bgcolor: 'action.hover' } }}
        >
          <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 700, minWidth: 0 }}>
            {robotName(robotId)}
          </Typography>
          <Typography noWrap sx={{ fontSize: fs.caption, color: 'text.secondary', ml: 'auto', flex: 'none' }}>
            {why}
          </Typography>
        </Stack>
      ))}
    </Box>
  );
}

/** One stop: what it holds, who set it, why and when. */
function StopLine({
  stop,
  nowMs,
  robotName,
  onSelectRobot,
  onRelease,
  blocked,
}: {
  stop: EstopStop;
  nowMs: number;
  robotName: (robotId: string) => string;
  onSelectRobot: (robotId: string) => void;
  onRelease?: () => void;
  /** Why it cannot be let go of now; empty when it can. */
  blocked: string;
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
        <Tooltip title={blocked}>
          <span style={{ flex: 'none' }}>
            <Button size="small" color="inherit" variant="outlined" disabled={blocked !== ''} onClick={onRelease}>
              {t('estopStatus.releaseOne')}
            </Button>
          </span>
        </Tooltip>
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
