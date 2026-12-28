import { useEffect, useState } from 'react';
import {
  Box,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { ChevronRight as OpenIcon, Close as CloseIcon, HourglassEmpty as WaitingIcon, WarningAmber as WarningIcon } from '../../components/icons';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';
import { fs } from '../../theme/tokens';
import { pollEvery } from '../../api/pollSignal';
import type { AlarmSet } from '../master/alarmSettings';
import type { RobotSettingsLive } from '../master/robotSettingsTypes';
import { useAlarmWords } from '../master/useAlarmWords';
import { useSettingWords } from '../master/useSettingWords';
import { settingRows, waitsUntil, type SettingRow } from './robotSettingsLive';

/** How often it is asked again while the details are open: a robot takes a setting in its own time. */
const REFRESH_MS = 5000;

/**
 * What the robot makes of the settings its model sets, among the popup's details: one line that says
 * how many it refuses or waits with, and the values one by one in a dialog. See ADR-088.
 *
 * The robot's own file still says what the model does not, so a value reads with where it is from.
 */
export default function RobotSettingsSection({
  robot,
  load,
}: {
  /** Display name of the robot. */
  robot: string;
  load: (signal: AbortSignal) => Promise<RobotSettingsLive>;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const { name, valueOf } = useSettingWords();
  const alarmWords = useAlarmWords();
  const alarmText = (set: AlarmSet | null) =>
    set
      ? [set.grade && alarmWords.grade(set.grade), alarmWords.summary(set)].filter(Boolean).join(' · ')
      : t('robotSettings.alarm.asBuilt');
  const nameOf = (row: SettingRow) => {
    if (row.path === 'unknown') return row.written;
    if (row.code === null) return name(row.path);
    const alarm = alarmWords.name({ key: row.code });
    return row.path === 'alarms.codes' ? alarm : `${alarm} · ${name(row.path)}`;
  };
  const [open, setOpen] = useState(false);
  const [state, setState] = useState<{ live: RobotSettingsLive } | { failed: string } | null>(null);

  useEffect(() => {
    const left = new AbortController();
    pollEvery(REFRESH_MS, left.signal, (signal) =>
      load(signal)
        .then((live) => setState({ live }))
        .catch((err: unknown) => {
          if (!left.signal.aborted) setState({ failed: err instanceof Error ? err.message : String(err) });
        }),
    );
    return () => left.abort();
  }, [load]);

  const live = state && 'live' in state ? state.live : null;
  const failed = state && 'failed' in state ? state.failed : null;
  const none = live?.takes_settings === false;
  const canOpen = live !== null && !none;

  const status = (row: SettingRow) => {
    if (row.refused) return `${t('robotSettings.live.refused')} · ${t(`robotSettings.reason.${row.refused}`)}`;
    if (row.waits) return t(`robotSettings.live.until.${waitsUntil(row, row.waits)}`);
    if (row.inForce === null) return t('robotSettings.live.unsaid');
    return row.sent === null ? t('robotSettings.live.fromFile') : '';
  };

  return (
    <>
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.75}
        data-popup-settings
        {...(canOpen ? buttonProps(() => setOpen(true)) : {})}
        sx={canOpen ? { ...FOCUS_RING, cursor: 'pointer' } : undefined}
      >
        {/* The gap keeps its words in line with the rows above, which have an icon. */}
        <Box sx={{ width: 15, flex: 'none' }} />
        <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary', flex: 1 }}>
          {t('robotSettings.tab')}
        </Typography>
        {live && live.refused.length > 0 && (
          <Stack direction="row" alignItems="center" spacing={0.25} sx={{ flex: 'none', color: 'probe.warningText' }}>
            <WarningIcon sx={{ fontSize: 14 }} />
            <Typography sx={{ fontSize: fs.help, fontWeight: 700 }}>
              {t('robotSettings.live.refusedCount', { count: live.refused.length })}
            </Typography>
          </Stack>
        )}
        {live && live.waiting.length > 0 && (
          <Typography sx={{ fontSize: fs.help, color: 'text.secondary', flex: 'none' }}>
            {t('robotSettings.live.waitingCount', { count: live.waiting.length })}
          </Typography>
        )}
        {(none || failed) && (
          <Typography noWrap title={failed ?? undefined} sx={{ fontSize: fs.help, color: failed ? 'probe.warningText' : 'text.secondary' }}>
            {failed ? t('robotSettings.live.failed') : t('robotSettings.live.takesNone')}
          </Typography>
        )}
        {canOpen && <OpenIcon sx={{ fontSize: 14, color: 'text.secondary', flex: 'none' }} />}
      </Stack>
      <Dialog open={open && canOpen} onClose={() => setOpen(false)} maxWidth="sm" fullWidth>
        <DialogTitle sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <span>
            <span>{t('robotSettings.tab')}</span>
            <Typography variant="body2" color="text.secondary" component="span" sx={{ display: 'block' }}>
              {robot}
            </Typography>
          </span>
          <IconButton onClick={() => setOpen(false)} aria-label={tc('action.close')}>
            <CloseIcon fontSize="small" />
          </IconButton>
        </DialogTitle>
        <DialogContent dividers sx={{ p: 0 }}>
          <Table size="small" data-robot-settings-live>
            <TableHead>
              <TableRow>
                <TableCell>{t('robotSettings.live.column.name')}</TableCell>
                <TableCell align="right">{t('robotSettings.live.column.set')}</TableCell>
                <TableCell align="right">{t('robotSettings.live.column.now')}</TableCell>
                <TableCell>{t('robotSettings.live.column.status')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {live &&
                settingRows(live, valueOf, alarmText).map((row) => {
                  const dim = row.sent === null && !row.refused && !row.waits;
                  return (
                    <TableRow key={row.key} data-live-setting={row.key} sx={dim ? { '& td': { color: 'text.secondary' } } : undefined}>
                      <TableCell sx={{ wordBreak: 'keep-all' }}>{nameOf(row)}</TableCell>
                      <TableCell align="right" sx={{ whiteSpace: row.code ? 'normal' : 'nowrap' }}>{row.sent ?? '—'}</TableCell>
                      <TableCell align="right" sx={{ whiteSpace: row.code ? 'normal' : 'nowrap' }}>{row.inForce ?? '—'}</TableCell>
                      <TableCell>
                        <Stack direction="row" alignItems="center" spacing={0.5} sx={row.refused ? { color: 'probe.warningText', fontWeight: 600 } : undefined}>
                          {row.refused && <WarningIcon sx={{ fontSize: 14, flex: 'none' }} />}
                          {!row.refused && row.waits && <WaitingIcon sx={{ fontSize: 14, flex: 'none' }} />}
                          <span>{status(row)}</span>
                        </Stack>
                      </TableCell>
                    </TableRow>
                  );
                })}
            </TableBody>
          </Table>
        </DialogContent>
      </Dialog>
    </>
  );
}
