import { useEffect, useRef, useState } from 'react';
import {
  Box,
  Button,
  ButtonBase,
  Checkbox,
  FormControlLabel,
  IconButton,
  Paper,
  Stack,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import { ChevronRight as FoldedIcon, Close as CloseIcon, ExpandMore as UnfoldedIcon } from '../../components/icons';
import { formatDateTime } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { MAP_INSET, mapSurface } from '../layout/mapChrome';
import { drawGrade, type SignalGrade } from '../layout/signalLayer';
import {
  SIGNAL_GRADES,
  SIGNAL_PERIODS,
  rateText,
  zoneKey,
  type MediumMap,
  type SignalMedium,
  type SignalPeriod,
  type SignalZone,
} from './signalMap';
import type { useSignalMap } from './useSignalMap';

const SWATCH = 16;

/** A grade's mark as the map draws it, by the same hand. */
function GradeSwatch({ grade }: { grade: SignalGrade }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const { palette } = useTheme();
  useEffect(() => {
    const canvas = ref.current;
    const pen = canvas?.getContext('2d');
    if (!canvas || !pen) return;
    pen.clearRect(0, 0, canvas.width, canvas.height);
    drawGrade(pen, grade, SWATCH, SWATCH, SWATCH * 2, palette.text.primary);
  }, [grade, palette]);
  return <canvas ref={ref} width={SWATCH * 2} height={SWATCH * 2} style={{ width: SWATCH, height: SWATCH }} aria-hidden />;
}

/**
 * The card beside the signal map while it is on: which medium and how many days it shows, since when
 * it was gathered, what its marks mean, and the dead zones, each of which takes the map to it. Folded,
 * it leaves the marks on the map and uncovers what lies under it.
 */
export default function SignalCard({
  map: { read, retry },
  shown,
  onMedium,
  days,
  onDays,
  showDrops,
  onShowDrops,
  picked,
  onPick,
  placeOf,
  bottomClearance,
  onClose,
}: {
  map: ReturnType<typeof useSignalMap>;
  /** The medium shown; null while the map has none. */
  shown: MediumMap | null;
  onMedium: (medium: SignalMedium) => void;
  days: SignalPeriod;
  onDays: (days: SignalPeriod) => void;
  showDrops: boolean;
  onShowDrops: (show: boolean) => void;
  /** The {@link zoneKey} of the zone picked. */
  picked: string | null;
  onPick: (zone: SignalZone) => void;
  /** The place a zone lies at, by the name people know. */
  placeOf: (zone: SignalZone) => string | null;
  /** Height at the bottom of the map that something else covers (px). */
  bottomClearance: number;
  onClose: () => void;
}) {
  const { t } = useTranslation('fleet');
  const { t: tc } = useTranslation('common');
  const [open, setOpen] = useState(true);
  const media = read?.map?.media ?? [];
  const minutes = read?.map ? Math.round(read.map.everySecs / 60) : null;
  const since = shown?.cells.window.observed_since_ms ?? null;
  const left = shown ? shown.cells.total_cells - shown.cells.cells.length : 0;
  const zones = shown?.zones.zones ?? [];
  const help = { fontSize: fs.help, color: 'text.secondary' } as const;

  const failure = read?.failure;
  const whyNot =
    failure && (failure.kind === 'refused' ? failure.detail : t(failure.kind === 'noAnswer' ? 'signalMap.noAnswer' : 'signalMap.noSession'));

  return (
    <Paper
      elevation={0}
      component="section"
      aria-label={t('signalMap.title')}
      data-testid="signal-card"
      sx={{
        ...mapSurface,
        position: 'absolute',
        top: MAP_INSET,
        right: MAP_INSET,
        zIndex: 2,
        width: 264,
        maxWidth: `calc(100% - ${MAP_INSET * 2}px)`,
        maxHeight: `calc(100% - ${bottomClearance + MAP_INSET * 2}px)`,
        display: 'flex',
        flexDirection: 'column',
      }}
    >
      <Stack direction="row" alignItems="center" sx={{ pl: 1.5, pr: 0.5, py: 0.5 }}>
        <Typography component="h3" sx={{ flex: 1, fontSize: fs.bodyStrong, fontWeight: 700 }}>
          {t('signalMap.title')}
        </Typography>
        <IconButton size="small" aria-label={t('signalMap.fold')} aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? <UnfoldedIcon fontSize="inherit" /> : <FoldedIcon fontSize="inherit" />}
        </IconButton>
        <IconButton size="small" aria-label={t('signalMap.close')} onClick={onClose}>
          <CloseIcon fontSize="inherit" />
        </IconButton>
      </Stack>
      <Stack spacing={1} sx={{ display: open ? 'flex' : 'none', px: 1.5, pb: 1.25, overflowY: 'auto', minHeight: 0 }}>
        <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
          <ToggleButtonGroup
            exclusive
            size="small"
            value={days}
            onChange={(_, value: SignalPeriod | null) => value !== null && onDays(value)}
            aria-label={t('signalMap.period')}
          >
            {SIGNAL_PERIODS.map((period) => (
              <ToggleButton key={period} value={period} sx={{ px: 1, py: 0.25, fontSize: fs.help }}>
                {t('signalMap.days', { count: period })}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
          {media.length > 1 && (
            <ToggleButtonGroup
              exclusive
              size="small"
              value={shown?.medium ?? null}
              onChange={(_, value: SignalMedium | null) => value !== null && onMedium(value)}
              aria-label={t('signalMap.medium')}
            >
              {media.map(({ medium }) => (
                <ToggleButton key={medium} value={medium} sx={{ px: 1, py: 0.25, fontSize: fs.help }}>
                  {t(`signalMap.media.${medium}`)}
                </ToggleButton>
              ))}
            </ToggleButtonGroup>
          )}
        </Stack>

        {whyNot && (
          <Stack role="alert" direction="row" spacing={1} alignItems="center">
            <Typography sx={{ flex: 1, minWidth: 0, fontSize: fs.help, color: 'error.main', overflowWrap: 'anywhere' }}>
              {read?.map ? t('signalMap.stale', { reason: whyNot }) : whyNot}
            </Typography>
            <Button size="small" variant="outlined" color="inherit" onClick={retry} sx={{ flex: 'none', fontSize: fs.help }}>
              {tc('error.retry')}
            </Button>
          </Stack>
        )}
        {!read && <Typography sx={help}>{t('signalMap.loading')}</Typography>}
        {minutes !== null && (
          <Typography data-signal-since={since ?? ''} sx={help}>
            {since === null
              ? t('signalMap.nothingYet', { minutes })
              : t('signalMap.since', { since: formatDateTime(since), minutes })}
          </Typography>
        )}

        <Box>
          <Stack direction="row" flexWrap="wrap" useFlexGap columnGap={1.25} rowGap={0.25}>
            {SIGNAL_GRADES.map((grade) => (
              <Stack key={grade} direction="row" spacing={0.5} alignItems="center" data-signal-legend={grade}>
                <GradeSwatch grade={grade} />
                <Typography sx={help}>{t(`signalMap.grade.${grade}`)}</Typography>
              </Stack>
            ))}
          </Stack>
          <Typography sx={help}>{t('signalMap.bare')}</Typography>
          {left > 0 && <Typography sx={help}>{t('signalMap.leftOut', { n: left })}</Typography>}
        </Box>
        <FormControlLabel
          sx={{ ml: -0.75, mr: 0 }}
          control={<Checkbox size="small" sx={{ p: 0.5 }} checked={showDrops} onChange={(_, checked) => onShowDrops(checked)} />}
          label={<Typography sx={{ fontSize: fs.help }}>{t(shown?.drops?.more ? 'signalMap.dropsNewest' : 'signalMap.drops', { n: shown?.drops?.drops.length })}</Typography>}
        />

        {read?.map && (
          <Box>
            <Typography sx={{ fontSize: fs.label, fontWeight: 700, mb: 0.5 }}>
              {t('signalMap.zones', { n: zones.length })}
            </Typography>
            {zones.length === 0 ? (
              <Typography sx={help}>{t(since === null ? 'signalMap.zonesUnknown' : 'signalMap.noZones')}</Typography>
            ) : (
              <Stack role="list" spacing={0.5}>
                {zones.map((zone) => {
                  const key = zoneKey(zone);
                  const place = placeOf(zone);
                  return (
                    <Box role="listitem" key={key}>
                      <ButtonBase
                        aria-pressed={picked === key}
                        data-signal-zone={key}
                        onClick={() => onPick(zone)}
                        sx={{
                          display: 'block',
                          width: '100%',
                          textAlign: 'left',
                          px: 1,
                          py: 0.75,
                          borderRadius: 1,
                          border: 1,
                          borderColor: picked === key ? 'primary.main' : 'divider',
                        }}
                      >
                        <Typography noWrap title={place ?? undefined} sx={{ fontSize: fs.label, fontWeight: 600 }}>
                          {place ? t('held.places.near', { node: place }) : `${zone.x.toFixed(1)}, ${zone.y.toFixed(1)}`}
                          {` · ${Math.round(zone.area_m2)} m²`}
                        </Typography>
                        <Typography sx={help}>
                          {zone.drops > 0
                            ? t('signalMap.zoneDrops', { rate: rateText(zone.drops_per_hour), robots: zone.robots })
                            : t('signalMap.zoneBySignal')}
                          {zone.low_dbm != null && ` · ${zone.low_dbm} dBm`}
                        </Typography>
                      </ButtonBase>
                    </Box>
                  );
                })}
              </Stack>
            )}
          </Box>
        )}
      </Stack>
    </Paper>
  );
}
