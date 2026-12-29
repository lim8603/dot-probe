import { useEffect, useState, type ReactNode } from 'react';
import {
  Box,
  LinearProgress,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import { visuallyHidden } from '@mui/utils';
import { useTranslation } from 'react-i18next';

import { currentFleetToken } from '../../api/client';
import EmptyState from '../../components/EmptyState';
import { formatDateTime } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { askFleet, FleetRequestError } from '../fleet/fleetRest';
import RunningSolutionPicker from '../fleet/RunningSolutionPicker';
import { loadPickedLive, pickLive, savePickedLive, useLiveSolutions, type LiveSolution } from '../fleet/useLiveSolutions';
import {
  ACTS,
  actRows,
  changeText,
  type CountRow,
  endingTotals,
  fetchOrderEndings,
  holdsWindow,
  MAX_ENDING_DAYS,
  type OrderEndingTally,
  payloadRows,
  UNFINISHED,
  unfinishedRows,
} from './orderEndings';

/** The periods a person compares, in days. */
const PERIODS = [1, 7, 30] as const;
type Period = (typeof PERIODS)[number];

interface Endings {
  loading: boolean;
  current: OrderEndingTally | null;
  /**
   * The doubled window, for the period before; null when it could not be read or the fleet's record
   * does not reach back over all of it.
   */
  wide: OrderEndingTally | null;
  /** Where the fleet's record begins when it does not reach back over the doubled window, else null. */
  heldFrom: number | null;
  error: 'ledgerOff' | { detail: string } | null;
}

/**
 * The floor's order endings over `days`, and over twice that for the period before.
 *
 * Read from the floor's own fleet, not the one the monitor last connected to: a site may run a
 * fleet per floor. Its main is asked first, then a backup that took the floor over, and the
 * doubled window comes from whichever answered so both counts share one ledger. A failed read of
 * the doubled window leaves the period before out rather than the whole card, and so does a record
 * that begins inside it: the orders it lacks would read as a fall to none.
 */
function useOrderEndings(live: LiveSolution | null, days: Period): Endings {
  const liveId = live?.id ?? null;
  // Empty when the floor's fleet address could not be read: another floor's fleet would answer.
  const urls = live?.consoleUrls?.join('\n') ?? '';
  const floor = `${liveId}|${urls}`;
  const [result, setResult] = useState<(Omit<Endings, 'loading'> & { floor: string; days: Period }) | null>(null);
  useEffect(() => {
    if (!liveId || !urls) return undefined;
    let alive = true;
    const token = currentFleetToken() ?? '';
    const at = `${liveId}|${urls}`;
    const wideDays = Math.min(days * 2, MAX_ENDING_DAYS);
    const both = async (base: string) => {
      const [current, wide] = await Promise.allSettled([
        fetchOrderEndings(base, token, days),
        fetchOrderEndings(base, token, wideDays),
      ]);
      if (current.status === 'rejected') throw current.reason;
      const now = Date.now();
      const whole = holdsWindow(current.value, wideDays, now);
      return {
        current: current.value,
        wide: whole && wide.status === 'fulfilled' && holdsWindow(wide.value, wideDays, now) ? wide.value : null,
        heldFrom: whole ? null : current.value.held_since_ms,
      };
    };
    void askFleet(urls.split('\n'), both).then(
      ({ value }) => {
        if (alive) setResult({ floor: at, days, ...value, error: null });
      },
      (reason: unknown) => {
        if (!alive) return;
        setResult({
          floor: at,
          days,
          current: null,
          wide: null,
          heldFrom: null,
          error:
            reason instanceof FleetRequestError && reason.status === 503
              ? 'ledgerOff'
              : { detail: reason instanceof Error ? reason.message : String(reason) },
        });
      },
    );
    return () => {
      alive = false;
    };
  }, [liveId, urls, days]);

  if (liveId && !urls) return { loading: false, current: null, wide: null, heldFrom: null, error: 'ledgerOff' };
  // While another period loads the last counts stay, labelled by their own window; another floor's
  // counts never show under this floor's name.
  const mine = result?.floor === floor ? result : null;
  const fresh = mine?.days === days;
  return {
    loading: liveId !== null && !fresh,
    current: mine?.current ?? null,
    wide: mine?.wide ?? null,
    heldFrom: mine?.heldFrom ?? null,
    error: fresh ? mine.error : null,
  };
}

const NUM_SX = { textAlign: 'right', fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap', px: 1.25 } as const;

/** One analysis card: a titled count table, its tooltip saying what it counts. */
function CountCard<C extends string>({
  title,
  tip,
  extra,
  keyHead,
  labelOf,
  columns,
  columnLabel,
  rows,
  days,
  empty,
  loading,
  cardId,
}: {
  title: string;
  tip: string;
  extra?: ReactNode;
  keyHead: string;
  labelOf: (key: string | null) => string;
  columns: readonly C[];
  columnLabel: (column: C) => string;
  rows: CountRow<C>[];
  /** The window the rows were counted over, which may lag the picked period while it loads. */
  days: number;
  empty: string;
  loading: boolean;
  cardId: string;
}) {
  const { t } = useTranslation('fleet');
  // Shown only where the server counted under a word this console has no column for.
  const hasOther = rows.some((row) => row.other > 0);
  return (
    <Paper variant="outlined" data-analysis-card={cardId} sx={{ borderRadius: 2.5, overflow: 'hidden', minWidth: 0 }}>
      {loading ? <LinearProgress sx={{ height: 2 }} /> : <Box sx={{ height: 2 }} />}
      <Stack direction="row" alignItems="baseline" spacing={1.5} sx={{ px: 2.5, pt: 1.75, pb: 1 }}>
        <Tooltip title={tip} placement="top-start" describeChild>
          <Typography component="h2" sx={{ fontSize: fs.panelTitle, fontWeight: 700 }}>
            {title}
          </Typography>
        </Tooltip>
        {extra}
      </Stack>
      {rows.length === 0 ? (
        <Typography sx={{ px: 2.5, pb: 2.5, pt: 1, fontSize: fs.caption, color: 'text.secondary' }}>
          {empty}
        </Typography>
      ) : (
        <Box sx={{ overflowX: 'auto', px: 1, pb: 1.5 }}>
          <Table size="small">
            <TableHead>
              <TableRow>
                <TableCell sx={{ fontSize: fs.tableHead, whiteSpace: 'nowrap' }}>{keyHead}</TableCell>
                {columns.map((column) => (
                  <TableCell key={column} sx={{ ...NUM_SX, fontSize: fs.tableHead }}>
                    {columnLabel(column)}
                  </TableCell>
                ))}
                {hasOther && <TableCell sx={{ ...NUM_SX, fontSize: fs.tableHead }}>{t('analysis.other')}</TableCell>}
                <TableCell sx={{ ...NUM_SX, fontSize: fs.tableHead }}>{t('analysis.thisPeriod', { count: days })}</TableCell>
                <Tooltip title={t('analysis.previousTip')} describeChild>
                  <TableCell sx={{ ...NUM_SX, fontSize: fs.tableHead }}>
                    {t('analysis.previousPeriod', { count: days })}
                  </TableCell>
                </Tooltip>
                <TableCell sx={{ ...NUM_SX, fontSize: fs.tableHead }}>{t('analysis.change')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((row) => (
                <TableRow key={row.key ?? ''} data-analysis-row={row.key ?? ''}>
                  {/* A long name takes a second line rather than push the comparison out of the card. */}
                  <TableCell sx={{ fontSize: fs.body, minWidth: 96, wordBreak: 'keep-all' }}>{labelOf(row.key)}</TableCell>
                  {columns.map((column) => (
                    <TableCell key={column} sx={{ ...NUM_SX, fontSize: fs.body, color: row.counts[column] ? 'text.primary' : 'text.secondary' }}>
                      {row.counts[column]}
                    </TableCell>
                  ))}
                  {hasOther && (
                    <TableCell data-analysis-other sx={{ ...NUM_SX, fontSize: fs.body, color: row.other ? 'text.primary' : 'text.secondary' }}>
                      {row.other}
                    </TableCell>
                  )}
                  <TableCell sx={{ ...NUM_SX, fontSize: fs.body, fontWeight: 700 }}>{row.total}</TableCell>
                  <TableCell sx={{ ...NUM_SX, fontSize: fs.body, color: 'text.secondary' }}>{row.previous ?? '—'}</TableCell>
                  <TableCell sx={{ ...NUM_SX, fontSize: fs.body }} data-analysis-change>
                    {changeText(row.total, row.previous) ?? '—'}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Box>
      )}
    </Paper>
  );
}

/**
 * Analysis: what on the floor a person can improve, read from the fleet's order record over a period
 * beside the period just before. Each card counts one question the way the server records it, most
 * first; nothing is weighted into a score, and a rise or fall is said in signed numbers, not colour.
 */
export default function AnalysisView() {
  const { t } = useTranslation('fleet');
  const { t: tc } = useTranslation('common');
  const { lives } = useLiveSolutions();
  const [pickedId, setPickedId] = useState<string | null>(loadPickedLive);
  const [days, setDays] = useState<Period>(7);
  const live = pickLive(lives, pickedId);
  const endings = useOrderEndings(live, days);

  const causes = t('held.causes', { returnObjects: true }) as Record<string, string>;
  // The server's own word where this console has none yet: a new cause still reads as something.
  // An operator's cancel and work a person had held go by one code, and the tally does not part them.
  const wordOf = (key: string) => (key === 'operator_cancel' ? t('analysis.byOperator') : (causes[key] ?? key));
  // Where a payload was left, in the held list's own words.
  const places = t('held.places', { returnObjects: true }) as Record<string, string>;

  const current = endings.current;
  const totals = current ? endingTotals(current) : null;
  const shownDays = current?.days ?? days;

  return (
    <Stack useFlexGap spacing={2} sx={{ height: '100%', px: 3.5, pb: 2, boxSizing: 'border-box', overflow: 'auto' }}>
      <Stack
        direction="row"
        spacing={2}
        alignItems="center"
        useFlexGap
        sx={{ mx: -3.5, px: 3.5, py: 1.25, bgcolor: 'background.paper', borderBottom: 1, borderColor: 'divider', flex: 'none' }}
      >
        <Typography component="h1" sx={visuallyHidden}>
          {tc('nav.analysis')}
        </Typography>
        <RunningSolutionPicker
          options={lives}
          value={live}
          onChange={(picked) => {
            const id = picked?.id ?? null;
            savePickedLive(id);
            setPickedId(id);
          }}
          barLabel={t('live.barLabel')}
          pickLabel={t('live.pick')}
          placeholder={t('live.none')}
          noResults={t('live.noResults')}
          groupOf={(option) => t(option.lifecycle === 'live' ? 'live.groupLive' : 'live.groupSimulation')}
        />
        <ToggleButtonGroup
          exclusive
          size="small"
          value={days}
          onChange={(_, value: Period | null) => value !== null && setDays(value)}
          aria-label={t('analysis.period')}
        >
          {PERIODS.map((period) => (
            <ToggleButton key={period} value={period} sx={{ px: 1.5, py: 0.25, fontSize: fs.label }}>
              {t('analysis.days', { count: period })}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
        {endings.heldFrom !== null && (
          <Typography data-analysis-held sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
            {t('analysis.heldFrom', { since: formatDateTime(endings.heldFrom) })}
          </Typography>
        )}
      </Stack>

      {!live ? (
        <EmptyState title={t('analysis.none')} />
      ) : endings.error ? (
        <EmptyState
          title={
            endings.error === 'ledgerOff'
              ? t('analysis.ledgerOff')
              : t('analysis.unreachable', { detail: endings.error.detail })
          }
        />
      ) : (
        <Box sx={{ display: 'grid', gap: 2, gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 460px), 1fr))', alignItems: 'start' }}>
          <CountCard
            cardId="acts"
            title={t('analysis.acts.title')}
            tip={t('analysis.acts.tip')}
            keyHead={t('analysis.acts.cause')}
            labelOf={(key) => (key === null ? t('analysis.acts.noCause') : wordOf(key))}
            columns={ACTS}
            columnLabel={(act) => t(`analysis.acts.${act}`)}
            rows={current ? actRows(current, endings.wide) : []}
            days={shownDays}
            empty={t('analysis.acts.empty')}
            loading={endings.loading}
          />
          <CountCard
            cardId="unfinished"
            title={t('analysis.unfinished.title')}
            tip={t('analysis.unfinished.tip')}
            extra={
              totals && (
                <Typography data-analysis-totals sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
                  {t('analysis.unfinished.totals', totals)}
                  {totals.rejected > 0 && ` · ${t('analysis.unfinished.rejected', { rejected: totals.rejected })}`}
                </Typography>
              )
            }
            keyHead={t('analysis.unfinished.reason')}
            labelOf={(key) => (key === null ? t('analysis.unfinished.noReason') : wordOf(key))}
            columns={UNFINISHED}
            columnLabel={(state) => t(`analysis.unfinished.${state}`)}
            rows={current ? unfinishedRows(current, endings.wide) : []}
            days={shownDays}
            empty={t('analysis.unfinished.empty')}
            loading={endings.loading}
          />
          <CountCard
            cardId="payload"
            title={t('analysis.payload.title')}
            tip={t('analysis.payload.tip')}
            keyHead={t('analysis.payload.place')}
            labelOf={(key) =>
              key === null
                ? t('analysis.payload.none')
                : key === 'named'
                  ? t('analysis.payload.named')
                  : (places[key] ?? key)
            }
            columns={UNFINISHED}
            columnLabel={(state) => t(`analysis.unfinished.${state}`)}
            rows={current ? payloadRows(current, endings.wide) : []}
            days={shownDays}
            empty={t('analysis.unfinished.empty')}
            loading={endings.loading}
          />
        </Box>
      )}
    </Stack>
  );
}
