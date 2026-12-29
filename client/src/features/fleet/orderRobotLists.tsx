import { memo, useRef, useState, type RefObject } from 'react';
import { Box, Button, Chip, Stack, Tooltip, Typography, type SxProps, type Theme } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import { Add as AddIcon } from '../../components/icons';
import { FOCUS_RING, activateOnKey, moveFocusInList } from '../../components/keyboard';
import { SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';
import PayloadChip from './PayloadChip';
import type { AlarmLive, Robot } from './fleetTypes';
import { ladenSlots, payloadMark, robotPayload } from './payloadMemory';
import { matchingRobots } from './robotSearch';
import { STATUS_TONE, modeIsTrustworthy, modeMark } from './robotStatus';

/** A robot an order can name: `POST /orders` takes the serial. */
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

/**
 * Fixed widths of a row's right-hand columns, so status badges and versions line up down the list
 * whatever their words. The status width fits the longest status word in every locale.
 */
const STATUS_W = 72;
const VERSION_W = 88;

/** Marks the row Enter would take while something is typed in the search. */
const bestMark = (best: boolean) =>
  best
    ? { 'data-order-best': true, sx: { boxShadow: (theme: Theme) => `inset 3px 0 0 ${theme.palette.primary.main}` } }
    : { sx: {} };

/**
 * The search above a robot list, so that a robot among hundreds is typed rather than scrolled to.
 * Enter takes the best match and the down arrow goes into the list. Spaces alone are no search, so
 * Enter then takes nothing.
 */
function RobotSearch({
  query,
  onQuery,
  onEnter,
  list,
  placeholder,
}: {
  query: string;
  onQuery: (query: string) => void;
  onEnter: () => void;
  list: RefObject<HTMLDivElement | null>;
  /** What the field finds robots by; the serial when not given. */
  placeholder?: string;
}) {
  const { t } = useTranslation('fleet');
  return (
    <SearchField
      block
      placeholder={placeholder ?? t('order.search')}
      value={query}
      onChange={onQuery}
      onKeyDown={(e) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          if (query.trim()) onEnter();
        } else if (e.key === 'ArrowDown') {
          e.preventDefault();
          const rows = list.current;
          (rows?.querySelector<HTMLElement>('[data-order-best]') ?? rows?.querySelector<HTMLElement>('[tabindex="0"]'))?.focus();
        }
      }}
    />
  );
}

/**
 * Serial, mode, payload mark and status: the facts that decide whether to pick a robot.
 *
 * `version` is the version of one software line the robot runs, drawn when a line is in question:
 * `null` = the robot does not run that line (a dash, not a blank), `undefined` = not drawn.
 */
function RobotFacts({ robot, alarms, version }: { robot: NamedRobot; alarms: AlarmLive[]; version?: string | null }) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const tone = robot.status ? (STATUS_TONE[robot.status] ?? 'disabled') : 'disabled';
  const mark = modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
  const aboard = robotPayload(robot, alarms);
  const payload = payloadMark(aboard);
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
        {payload && <PayloadChip mark={payload} slots={ladenSlots(aboard)} />}
        <Box sx={{ flex: 1 }} />
        {version !== undefined && (
          <Typography
            noWrap
            title={version ?? undefined}
            data-order-robot-version={version ?? ''}
            sx={{
              flex: 'none',
              width: VERSION_W,
              textAlign: 'right',
              fontSize: fs.caption,
              color: 'text.secondary',
              fontVariantNumeric: 'tabular-nums',
            }}
          >
            {version ?? '—'}
          </Typography>
        )}
        <Chip
          label={robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
          color={tone === 'disabled' ? 'default' : tone}
          variant={tone === 'disabled' ? 'outlined' : 'filled'}
          sx={{ flex: 'none', width: STATUS_W, height: 20, fontSize: fs.badge, '& .MuiChip-label': { px: 0.5 } }}
        />
    </>
  );
}

/**
 * Column heads over a robot list whose rows draw a version, so the version reads as the chosen
 * line's and not the robot's own. Kept outside the list: a listbox holds only its options.
 */
function RobotListHead({ version }: { version: string }) {
  const { t } = useTranslation('fleet');
  const head = { fontSize: fs.tableHead, fontWeight: 700, color: 'probe.textFaint', whiteSpace: 'nowrap' } as const;
  return (
    <Stack direction="row" alignItems="center" spacing={1.125} data-order-list-head sx={{ px: 1.375, flex: 'none' }}>
      <Box sx={{ width: 16, flex: 'none' }} />
      <Typography sx={head}>{t('order.head.serial')}</Typography>
      <Box sx={{ flex: 1 }} />
      <Typography noWrap title={version} sx={{ ...head, width: VERSION_W, flex: 'none', textAlign: 'right' }}>
        {version}
      </Typography>
      <Typography sx={{ ...head, width: STATUS_W, flex: 'none', textAlign: 'center' }}>{t('order.head.status')}</Typography>
    </Stack>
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
  /** Id of the named robot; `''` = none. */
  value: string;
  /** `null` = none named. */
  onChange: (robot: NamedRobot | null) => void;
  roster: NamedRobot[];
  alarms: AlarmLive[];
  /** Why "none" cannot be chosen; the row then stays visible and disabled. */
  noneBlocked?: string;
  dataAttr: string;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [query, setQuery] = useState('');
  const list = useRef<HTMLDivElement>(null);
  const matches = matchingRobots(roster, query);
  const typed = query.trim();
  // The named robot stays in sight whatever is typed: an order never names a robot off screen.
  const named = roster.find((r) => r.robotId === value);
  const shown = named && !matches.includes(named) ? [named, ...matches] : matches;
  const best = typed ? matches[0] : undefined;
  const rows: Array<NamedRobot | null> = [null, ...shown];
  const noneOpen = noneBlocked === undefined;
  // The group's one tab stop: the chosen row, or the first that can be chosen.
  const chosen = (value !== '' || noneOpen) && rows.some((r) => (r?.robotId ?? '') === value);
  const tabStop = chosen ? value : noneOpen ? '' : (shown[0]?.robotId ?? '');
  return (
    <>
      <RobotSearch query={query} onQuery={setQuery} onEnter={() => best && onChange(best)} list={list} />
      <Box ref={list} role="radiogroup" aria-label={label} onKeyDown={(e) => moveFocusInList(e, 'radio')?.click()} sx={LIST_BOX}>
        {rows.map((robot) => {
          const id = robot?.robotId ?? '';
          const blocked = !robot && !noneOpen;
          const on = value === id && !blocked;
          const mark = bestMark(best !== undefined && robot === best);
          return (
            <Tooltip key={id || '__none__'} title={blocked ? noneBlocked : ''}>
              <Stack
                role="radio"
                aria-checked={on}
                aria-disabled={blocked || undefined}
                tabIndex={id === tabStop ? 0 : -1}
                {...{ [dataAttr]: robot?.serialNumber ?? 'none' }}
                data-order-best={mark['data-order-best']}
                direction="row"
                alignItems="center"
                spacing={1.125}
                onClick={() => {
                  if (!blocked) onChange(robot);
                }}
                onKeyDown={(e) => activateOnKey(e, () => !blocked && onChange(robot))}
                sx={{
                  ...ROW,
                  cursor: blocked ? 'not-allowed' : 'pointer',
                  opacity: blocked ? 0.45 : 1,
                  bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
                  ...mark.sx,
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
        {typed && matches.length === 0 && <EmptyState variant="line" title={t('order.noMatch')} />}
      </Box>
    </>
  );
});

/** The robots of the roster, any number of them checked. */
export const RobotCheckList = memo(function RobotCheckList({
  label,
  selected,
  onToggle,
  onAdd,
  roster,
  alarms,
  versions,
  lineVersions,
}: {
  label: string;
  /** Ids of the checked robots. */
  selected: ReadonlySet<string>;
  onToggle: (robot: NamedRobot) => void;
  /** Takes a serial typed in that the roster does not hold. */
  onAdd: (serial: string) => void;
  roster: NamedRobot[];
  alarms: AlarmLive[];
  /** Every version each robot runs, by robot id: the search finds robots by them too. */
  versions?: ReadonlyMap<string, readonly string[]>;
  /** The line in question: its name heads the version column, and its version by robot id is drawn per row. */
  lineVersions?: { name: string; byRobot: ReadonlyMap<string, string> };
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [query, setQuery] = useState('');
  const list = useRef<HTMLDivElement>(null);
  const versionsOf = (r: NamedRobot) => versions?.get(r.robotId) ?? [];
  const matches = matchingRobots(roster, query, versionsOf);
  // Spaces around a serial are not part of it, and spaces alone are no search.
  const typed = query.trim().toUpperCase();
  // A version typed in finds robots; it is not a serial to add.
  const unlisted =
    typed !== '' &&
    !roster.some((r) => r.serialNumber.toUpperCase() === typed || versionsOf(r).some((v) => v.toUpperCase().includes(typed)));
  const unpicked = matches.filter((r) => !selected.has(r.robotId));
  // Cleared once taken, so the next serial is typed straight away.
  const take = (robot: NamedRobot) => {
    if (!selected.has(robot.robotId)) onToggle(robot);
    setQuery('');
  };
  const add = () => {
    onAdd(typed);
    setQuery('');
  };
  const takeAll = () => {
    for (const r of unpicked) onToggle(r);
    setQuery('');
  };
  return (
    <>
      <RobotSearch
        query={query}
        onQuery={setQuery}
        onEnter={() => (matches[0] ? take(matches[0]) : add())}
        list={list}
        placeholder={versions ? t('order.searchWithVersion') : undefined}
      />
      {lineVersions && <RobotListHead version={t('order.head.version', { line: lineVersions.name })} />}
      <Box
        ref={list}
        role="listbox"
        aria-label={label}
        aria-multiselectable
        onKeyDown={(e) => moveFocusInList(e, 'option')}
        sx={LIST_BOX}
      >
        {roster.length === 0 && <EmptyState variant="line" title={t('order.noRobots')} />}
        {typed && matches.length === 0 && <EmptyState variant="line" title={t('order.noMatch')} />}
        {matches.map((robot, i) => {
          const on = selected.has(robot.robotId);
          const mark = bestMark(typed !== '' && i === 0);
          return (
            <Stack
              key={robot.robotId}
              role="option"
              aria-selected={on}
              tabIndex={i === 0 ? 0 : -1}
              direction="row"
              alignItems="center"
              spacing={1.125}
              onClick={() => onToggle(robot)}
              onKeyDown={(e) => activateOnKey(e, () => onToggle(robot))}
              data-order-best={mark['data-order-best']}
              sx={{ ...ROW, cursor: 'pointer', bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent', ...mark.sx }}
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
              <RobotFacts
                robot={robot}
                alarms={alarms}
                version={lineVersions ? (lineVersions.byRobot.get(robot.robotId) ?? null) : undefined}
              />
            </Stack>
          );
        })}
      </Box>
      {typed && (unpicked.length > 0 || unlisted) && (
        <Stack direction="row" spacing={1} sx={{ flex: 'none' }}>
          {/* Every robot found at once: what a version typed in is for. */}
          {unpicked.length > 0 && (
            <Button variant="outlined" color="inherit" size="small" onClick={takeAll} data-order-take-all>
              {t('order.takeAll', { count: unpicked.length })}
            </Button>
          )}
          {unlisted && (
            <Button variant="outlined" color="inherit" size="small" startIcon={<AddIcon />} onClick={add} data-order-serial-add>
              {t('order.addSerial', { serial: typed })}
            </Button>
          )}
        </Stack>
      )}
    </>
  );
});
