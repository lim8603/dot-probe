import { memo } from 'react';
import { Box, Chip, Stack, Tooltip, Typography, type SxProps, type Theme } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import { FOCUS_RING, activateOnKey, moveFocusInList } from '../../components/keyboard';
import { fs } from '../../theme/tokens';
import PayloadChip from './PayloadChip';
import type { AlarmLive, Robot } from './fleetTypes';
import { payloadMark, robotPayload } from './payloadMemory';
import { STATUS_TONE, modeIsTrustworthy, modeMark } from './robotStatus';

/** A robot an order can name: the server joins on the serial. */
export type NamedRobot = Robot & { serialNumber: string };

/**
 * The box of a robot list: it takes the height its column has left and scrolls on its own, so a
 * large fleet never lengthens the dialog. Stacked columns (a narrow window) let the body scroll
 * instead, which keeps one scroller inside another from ever happening.
 */
const LIST_BOX: SxProps<Theme> = {
  flex: { sm: '1 1 0' },
  minHeight: { sm: 0 },
  overflowY: { sm: 'auto' },
  border: '1px solid',
  borderColor: 'divider',
  borderRadius: 2,
};

const ROW: SxProps<Theme> = {
  ...FOCUS_RING,
  px: 1.25,
  py: 1,
  borderBottom: '1px solid',
  borderColor: 'divider',
  '&:last-of-type': { borderBottom: 'none' },
};

/** Serial, mode, payload mark and status: the facts that decide whether to pick a robot. */
function RobotFacts({ robot, alarms }: { robot: NamedRobot; alarms: AlarmLive[] }) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const tone = robot.status ? (STATUS_TONE[robot.status] ?? 'disabled') : 'disabled';
  const mark = modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
  const payload = payloadMark(robotPayload(robot, alarms));
  return (
    <>
      <Typography sx={{ fontSize: fs.label, fontWeight: 700, fontVariantNumeric: 'tabular-nums', flex: 'none' }}>
        {robot.serialNumber}
      </Typography>
      {mark && (
        <Box
          component="span"
          sx={{
            flex: 'none',
            px: 0.625,
            height: 16,
            lineHeight: '16px',
            borderRadius: 0.75,
            fontSize: fs.badge,
            fontWeight: 600,
            bgcolor: theme.palette.mode === 'dark' ? mark.colorDark : mark.color,
            color: 'common.white',
          }}
        >
          {t(mark.labelKey)}
        </Box>
      )}
      {payload && <PayloadChip mark={payload} />}
      <Box sx={{ flex: 1 }} />
      <Chip
        label={robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
        color={tone === 'disabled' ? 'default' : tone}
        variant={tone === 'disabled' ? 'outlined' : 'filled'}
        sx={{ flex: 'none', height: 20, fontSize: fs.badge }}
      />
    </>
  );
}

/** A robot to name, as one choice among the roster with "none" first: the fleet then picks. */
export const RobotPinList = memo(function RobotPinList({
  label,
  value,
  onChange,
  roster,
  alarms,
  noneBlocked,
  dataAttr,
}: {
  /** Names the group for assistive tech; the column heading shows it. */
  label: string;
  /** The named serial; `''` = none. */
  value: string;
  onChange: (serial: string) => void;
  roster: NamedRobot[];
  alarms: AlarmLive[];
  /** Why "none" cannot be chosen; the row then stays visible and disabled. */
  noneBlocked?: string;
  dataAttr: string;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const rows: Array<NamedRobot | null> = [null, ...roster];
  const noneOpen = noneBlocked === undefined;
  // The group's one tab stop: the chosen row, or the first that can be chosen.
  const chosen = (value !== '' || noneOpen) && rows.some((r) => (r?.serialNumber ?? '') === value);
  const tabStop = chosen ? value : noneOpen ? '' : (roster[0]?.serialNumber ?? '');
  return (
    <Box role="radiogroup" aria-label={label} onKeyDown={(e) => moveFocusInList(e, 'radio')?.click()} sx={LIST_BOX}>
      {rows.map((robot) => {
        const serial = robot?.serialNumber ?? '';
        const blocked = !robot && !noneOpen;
        const on = value === serial && !blocked;
        return (
          <Tooltip key={serial || '__none__'} title={blocked ? noneBlocked : ''}>
            <Stack
              role="radio"
              aria-checked={on}
              aria-disabled={blocked || undefined}
              tabIndex={serial === tabStop ? 0 : -1}
              {...{ [dataAttr]: serial || 'none' }}
              direction="row"
              alignItems="center"
              spacing={1.125}
              onClick={() => {
                if (!blocked) onChange(serial);
              }}
              onKeyDown={(e) => activateOnKey(e, () => !blocked && onChange(serial))}
              sx={{
                ...ROW,
                cursor: blocked ? 'not-allowed' : 'pointer',
                opacity: blocked ? 0.45 : 1,
                bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
              }}
            >
              <Box
                sx={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  width: 16,
                  height: 16,
                  flex: 'none',
                  borderRadius: '50%',
                  border: '1px solid',
                  borderColor: on ? 'primary.main' : 'divider',
                }}
              >
                {on && <Box sx={{ width: 8, height: 8, borderRadius: '50%', bgcolor: 'primary.main' }} />}
              </Box>
              {robot ? (
                <RobotFacts robot={robot} alarms={alarms} />
              ) : (
                <Typography sx={{ fontSize: fs.label, color: 'text.secondary' }}>{t('order.move.pinNone')}</Typography>
              )}
            </Stack>
          </Tooltip>
        );
      })}
    </Box>
  );
});

/** The robots of the roster, any number of them checked. */
export const RobotCheckList = memo(function RobotCheckList({
  label,
  selected,
  onToggle,
  roster,
  alarms,
}: {
  label: string;
  selected: string[];
  onToggle: (serial: string) => void;
  roster: NamedRobot[];
  alarms: AlarmLive[];
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  return (
    <Box
      role="listbox"
      aria-label={label}
      aria-multiselectable
      onKeyDown={(e) => moveFocusInList(e, 'option')}
      sx={LIST_BOX}
    >
      {roster.length === 0 && <EmptyState variant="line" title={t('order.noRobots')} />}
      {roster.map((robot, i) => {
        const on = selected.includes(robot.serialNumber);
        return (
          <Stack
            key={robot.robotId}
            role="option"
            aria-selected={on}
            tabIndex={i === 0 ? 0 : -1}
            direction="row"
            alignItems="center"
            spacing={1.125}
            onClick={() => onToggle(robot.serialNumber)}
            onKeyDown={(e) => activateOnKey(e, () => onToggle(robot.serialNumber))}
            sx={{ ...ROW, cursor: 'pointer', bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent' }}
          >
            <Box
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 16,
                height: 16,
                flex: 'none',
                borderRadius: '4px',
                border: '1px solid',
                borderColor: on ? 'primary.main' : 'divider',
                bgcolor: on ? 'primary.main' : 'transparent',
                color: 'primary.contrastText',
                fontSize: fs.tag,
                lineHeight: 1,
              }}
            >
              {on ? '✓' : ''}
            </Box>
            <RobotFacts robot={robot} alarms={alarms} />
          </Stack>
        );
      })}
    </Box>
  );
});
