import { useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  FormControlLabel,
  Radio,
  RadioGroup,
  Stack,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import { Check as CheckIcon, WarningAmber as WarningIcon } from '../../components/icons';
import EmptyState from '../../components/EmptyState';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import type { HeldMission, SettleOutcome } from './heldApi';
import { hasRobot, heldCause, heldMinutes, heldOutcome, heldPlace, type FleetT } from './heldText';

/**
 * Held missions (TASK-169): the list under the order tab's "held" filter and the two acts on a row,
 * resume and settle. One row per mission; each act is confirmed on its own, with no bulk action,
 * because each needs someone to look at the payload first.
 */

const SETTLE_OUTCOMES: SettleOutcome[] = ['delivered', 'returned_to_origin', 'elsewhere', 'unknown'];

/** Ports offered as the typed "elsewhere" narrows them. */
const SUGGESTED_PORTS = 6;

export interface HeldListProps {
  held: HeldMission[];
  nowMs: number | null;
  robotName: (robotId: string) => string | null;
  selectedRobotId: string | null;
  onSelectRobot: (robotId: string | null) => void;
  onResume: (missionId: string) => Promise<void>;
  onSettle: (missionId: string, outcome: SettleOutcome, place: string | null) => Promise<void>;
  /** Live solution, whose ports the settle dialog suggests for "elsewhere". */
  solutionId: string | null;
}

export function HeldList({
  held,
  nowMs,
  robotName,
  selectedRobotId,
  onSelectRobot,
  onResume,
  onSettle,
  solutionId,
}: HeldListProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [dialog, setDialog] = useState<{ kind: 'resume' | 'settle'; row: HeldMission } | null>(null);

  const robotOf = (row: HeldMission) =>
    hasRobot(row) ? (robotName(row.robot_id) ?? row.robot_id.slice(0, 8)) : t('held.noRobot');

  if (held.length === 0) {
    return <EmptyState variant="line" title={t('held.empty')} />;
  }

  return (
    <>
      <Stack spacing={1} role="list" aria-label={t('held.stat')}>
        {held.map((row) => {
          const selectable = hasRobot(row);
          const selected = selectable && row.robot_id === selectedRobotId;
          const minutes = heldMinutes(nowMs, row.since_ms);
          const resolvedColor = row.resumable ? theme.palette.success.main : theme.palette.warning.dark;
          return (
            <Stack
              key={row.mission_id}
              role="listitem"
              data-held={row.mission_id}
              spacing={1.1}
              // A row without a robot has nothing to select; only its buttons act.
              onClick={selectable ? () => onSelectRobot(selected ? null : row.robot_id) : undefined}
              sx={{
                px: 1.5,
                py: 1.4,
                borderRadius: 2,
                cursor: selectable ? 'pointer' : 'default',
                border: '1px solid',
                borderColor: selected ? 'primary.main' : 'divider',
                bgcolor: selected ? alpha(theme.palette.primary.main, 0.1) : 'background.paper',
              }}
            >
              <Stack direction="row" spacing={1} alignItems="baseline" sx={{ minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 700, minWidth: 0 }}>
                  {row.external_id}
                </Typography>
                <Typography noWrap sx={{ fontSize: fs.label, fontWeight: 600, color: 'text.secondary', flex: 'none' }}>
                  {robotOf(row)}
                </Typography>
                <Typography
                  sx={{ ml: 'auto', flex: 'none', fontSize: fs.help, color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}
                >
                  {minutes === null ? '—' : t('held.elapsed', { min: minutes })}
                </Typography>
              </Stack>
              <Box sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.5, rowGap: 0.5, alignItems: 'center' }}>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('held.cause')}</Typography>
                <Stack direction="row" spacing={1} alignItems="center" sx={{ minWidth: 0 }}>
                  <Typography noWrap sx={{ fontSize: fs.help, fontWeight: 600 }}>
                    {heldCause(t, row.cause)}
                  </Typography>
                  <Stack
                    direction="row"
                    spacing={0.4}
                    alignItems="center"
                    data-held-resolved={row.resumable}
                    sx={{ flex: 'none', color: resolvedColor, fontSize: fs.badge, fontWeight: 700 }}
                  >
                    {row.resumable ? <CheckIcon sx={{ fontSize: 12 }} /> : <WarningIcon sx={{ fontSize: 12 }} />}
                    <span>{row.resumable ? t('held.cleared') : t('held.stillActive')}</span>
                  </Stack>
                </Stack>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('held.payload')}</Typography>
                <Typography noWrap sx={{ fontSize: fs.help, fontWeight: 600 }}>
                  {heldPlace(t, row)}
                </Typography>
              </Box>
              <Stack direction="row" spacing={1}>
                <Button
                  fullWidth
                  size="small"
                  variant="outlined"
                  color="inherit"
                  data-held-settle
                  onClick={(e) => {
                    e.stopPropagation();
                    setDialog({ kind: 'settle', row });
                  }}
                >
                  {t('held.settle')}
                </Button>
                {/* A disabled button receives no pointer events, so the span carries the tooltip. */}
                <Tooltip
                  placement="top"
                  title={row.can_resume ? '' : t('held.cannotResume', { cause: heldCause(t, row.cause) })}
                >
                  <Box component="span" sx={{ flex: 1, display: 'flex' }}>
                    <Button
                      fullWidth
                      size="small"
                      variant="contained"
                      disabled={!row.can_resume}
                      data-held-resume
                      onClick={(e) => {
                        e.stopPropagation();
                        setDialog({ kind: 'resume', row });
                      }}
                    >
                      {t('held.resume')}
                    </Button>
                  </Box>
                </Tooltip>
              </Stack>
            </Stack>
          );
        })}
      </Stack>
      {dialog?.kind === 'resume' && (
        <ResumeHeldDialog
          row={dialog.row}
          robot={hasRobot(dialog.row) ? robotOf(dialog.row) : null}
          onClose={() => setDialog(null)}
          onResume={onResume}
        />
      )}
      {dialog?.kind === 'settle' && (
        <SettleHeldDialog
          row={dialog.row}
          robot={robotOf(dialog.row)}
          solutionId={solutionId}
          onClose={() => setDialog(null)}
          onSettle={onSettle}
        />
      )}
    </>
  );
}

/** The dialog subtitle: which order, which robot, why it stopped. */
function heldSubtitle(t: FleetT, row: HeldMission, robot: string): string {
  return [row.external_id, robot, heldCause(t, row.cause)].join(' · ');
}

function ResumeHeldDialog({
  row,
  robot,
  onClose,
  onResume,
}: {
  row: HeldMission;
  /** Display name, or null when no robot is bound. */
  robot: string | null;
  onClose: () => void;
  onResume: (missionId: string) => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  return (
    <FormDialogFrame
      open
      narrow
      title={t('held.resume')}
      subtitle={heldSubtitle(t, row, robot ?? t('held.noRobot'))}
      onSubmit={(e) => {
        e.preventDefault();
        setBusy(true);
        setError(null);
        onResume(row.mission_id)
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      // Resuming is a physical act that cannot be taken back; with the cause still there it goes
      // ahead only as a deliberate override.
      submitColor={row.resumable ? 'primary' : 'warning'}
      submitLabel={row.resumable ? t('held.resume') : t('held.resumeAnyway')}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('held.failed', { reason: error })}</Alert> : undefined}
    >
      <Typography sx={{ fontSize: fs.body }}>
        {robot ? t('held.resumeLine', { robot }) : t('held.resumeLineNoRobot')}
      </Typography>
      {!row.resumable && (
        <Alert severity="warning" icon={<WarningIcon fontSize="inherit" />} data-held-cause-active>
          {t('held.causeStillActive', { cause: heldCause(t, row.cause) })}
        </Alert>
      )}
    </FormDialogFrame>
  );
}

function SettleHeldDialog({
  row,
  robot,
  solutionId,
  onClose,
  onSettle,
}: {
  row: HeldMission;
  robot: string;
  solutionId: string | null;
  onClose: () => void;
  onSettle: (missionId: string, outcome: SettleOutcome, place: string | null) => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [choice, setChoice] = useState<SettleOutcome | null>(null);
  const [place, setPlace] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const overlay = useOverlayDocument(choice === 'elsewhere' && solutionId ? solutionId : undefined);

  const suggestions = useMemo(() => {
    const query = place.trim().toLowerCase();
    return overlay.doc.ports
      .map((p) => p.label || p.id)
      .filter((name) => !query || name.toLowerCase().includes(query))
      .slice(0, SUGGESTED_PORTS);
  }, [overlay.doc.ports, place]);

  const why =
    choice === null ? t('held.pickWhere') : choice === 'elsewhere' && !place.trim() ? t('held.enterPlace') : null;

  return (
    <FormDialogFrame
      open
      title={t('held.settle')}
      subtitle={heldSubtitle(t, row, robot)}
      onSubmit={(e) => {
        e.preventDefault();
        if (choice === null || why) return;
        setBusy(true);
        setError(null);
        onSettle(row.mission_id, choice, choice === 'elsewhere' ? place.trim() : null)
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('held.settle')}
      submitDisabled={why !== null}
      submitWhy={why ?? undefined}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('held.failed', { reason: error })}</Alert> : undefined}
    >
      <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>{t('held.settleQuestion')}</Typography>
      <RadioGroup
        aria-label={t('held.settleQuestion')}
        value={choice ?? ''}
        onChange={(e) => setChoice(e.target.value as SettleOutcome)}
        sx={{ gap: 0.75 }}
      >
        {SETTLE_OUTCOMES.map((outcome) => {
          const chosen = choice === outcome;
          // Delivered completes the order; anything else ends it as it would have when it stopped.
          const reported = heldOutcome(t, outcome === 'delivered' ? 'completed' : row.outcome);
          return (
            <FormControlLabel
              key={outcome}
              value={outcome}
              data-settle-option={outcome}
              control={<Radio size="small" />}
              label={
                <Stack direction="row" alignItems="center" spacing={1.25} sx={{ width: '100%' }}>
                  <Typography sx={{ fontSize: fs.body, fontWeight: chosen ? 700 : 500 }}>
                    {t(`held.settleOptions.${outcome}`)}
                  </Typography>
                  <Typography sx={{ ml: 'auto', fontSize: fs.help, color: 'text.secondary', whiteSpace: 'nowrap' }}>
                    {t('held.reportedAs', { outcome: reported })}
                  </Typography>
                </Stack>
              }
              slotProps={{ typography: { component: 'div', sx: { flex: 1 } } }}
              sx={{
                m: 0,
                pr: 1.5,
                borderRadius: 1.5,
                border: '1px solid',
                borderColor: chosen ? 'primary.main' : 'divider',
                bgcolor: chosen ? alpha(theme.palette.primary.main, 0.08) : 'transparent',
              }}
            />
          );
        })}
      </RadioGroup>
      {choice === 'elsewhere' && (
        <Stack spacing={1}>
          <TextField
            autoFocus
            value={place}
            onChange={(e) => setPlace(e.target.value)}
            placeholder={t('held.placeHint')}
            slotProps={{ htmlInput: { 'data-settle-place': true, 'aria-label': t('held.settleOptions.elsewhere') } }}
          />
          {suggestions.length > 0 && (
            <Stack direction="row" spacing={0.75} flexWrap="wrap" useFlexGap>
              {suggestions.map((name) => (
                <Chip key={name} label={name} size="small" variant="outlined" onClick={() => setPlace(name)} />
              ))}
            </Stack>
          )}
        </Stack>
      )}
    </FormDialogFrame>
  );
}
