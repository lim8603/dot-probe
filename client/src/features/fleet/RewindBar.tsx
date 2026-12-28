import { memo, useCallback, useId, useMemo, useRef } from 'react';
import { Box, Button, IconButton, Stack, ToggleButton, ToggleButtonGroup, Tooltip, Typography, alpha, useTheme } from '@mui/material';
import {
  History as HistoryIcon,
  Pause as PauseIcon,
  PlayArrow as PlayIcon,
  Sensors as LiveIcon,
  Settings as SettingsIcon,
  WifiOff as OfflineIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { fs } from '../../theme/tokens';
import { MAP_INSET, mapSurface } from '../layout/mapChrome';
import { REWIND_ACCENT, localClockFrom, type RecordedSpan } from './fleetRewind';
import type { RewindMode, RewindSpeed } from './fleetSlice';
import type { MarkBucket, MarkTrack } from './fleetRewindMarks';
import { eventDetail, eventHeadline } from './alarmText';
import { recordedWallMs } from './fleetOpsHistory';

/** Track length in ms while live until the recording says how long it keeps. */
const LIVE_TRACK_SPAN_MS = 600_000;

export interface RewindBarProps {
  mode: RewindMode;
  speed: RewindSpeed;
  /** Playhead, wall-clock epoch ms. */
  playheadMs: number;
  windowStartMs: number;
  windowEndMs: number;
  /** Wall clock of the latest live frame, for the "now" label and the held counter; null before it. */
  liveNowMs: number | null;
  /**
   * How long the track is while live, ms: the retention the recording keeps; null until read. It
   * changes only when the recording is read again, so the marks do not move on every frame.
   */
  trackLengthMs?: number | null;
  /** The stretches the recording holds on the track; the rest is drawn as nothing recorded. */
  spans?: RecordedSpan[];
  /** Playback paused at the end of a stretch with more recorded later. */
  atSpanEnd?: boolean;
  /** Whether the monitoring socket is connected; when not, the live cues (green, "now", hint) are dropped. */
  connected?: boolean;
  /** Runtime robot_id to display name (serial) for the tooltip's "who"; UUIDs are never shown. */
  robotName?: (robotId: string) => string | null;
  /** Event marks on the track, folded into buckets; null draws none. */
  marks: MarkTrack | null;
  showEventMarks: boolean;
  loading: boolean;
  /** Enters rewind from live; with `atMs`, scrubs there once the window is loaded. */
  onEnter: (atMs?: number) => void;
  onScrub: (ms: number) => void;
  onPlayPause: () => void;
  onSpeed: (speed: RewindSpeed) => void;
  onExit: () => void;
  /**
   * Opens the retention settings dialog from the gear at the bar's right end (ADR-056). Retention
   * shares a subject with this bar (the rewind range). The gear is hidden when omitted.
   */
  onOpenSettings?: () => void;
}

const SPEEDS: RewindSpeed[] = [1, 2, 4];

/**
 * One bucket's mark on the track. It names the bucket's most urgent event, who and when, and how
 * many more fell in the same bucket; pressing it seeks to that event.
 */
const TickMark = memo(function TickMark({
  bucket,
  leftPct,
  who,
  clock,
  isLive,
  onEnter,
  onScrub,
  robotName,
}: {
  bucket: MarkBucket;
  /** Position on the tick layer, in percent of the track width. */
  leftPct: number;
  who: string | null;
  clock: string;
  isLive: boolean;
  onEnter: (atMs?: number) => void;
  onScrub: (ms: number) => void;
  /** Names the robots an event's values name by id. */
  robotName?: (robotId: string) => string | null;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const { event, level, count } = bucket;
  const at = recordedWallMs(event) ?? event.sim_time_ms;
  const color =
    level === 'alarm'
      ? theme.palette.error.main
      : level === 'done'
        ? theme.palette.success.main
        : theme.palette.text.secondary;
  return (
    <Tooltip
      placement="top"
      title={
        <Box sx={{ textAlign: 'center' }}>
          <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>
            {[eventHeadline(t, event), who].filter(Boolean).join(' · ')}
          </Typography>
          <Typography sx={{ fontSize: fs.tag, opacity: 0.8, fontVariantNumeric: 'tabular-nums' }}>
            {[clock, eventDetail(t, event, robotName)].filter(Boolean).join(' · ')}
          </Typography>
          {count > 1 && (
            <Typography sx={{ fontSize: fs.tag, opacity: 0.8 }}>{t('rewind.moreEvents', { n: count - 1 })}</Typography>
          )}
        </Box>
      }
    >
      <Box
        data-rewind-tick
        onPointerDown={(e) => {
          e.stopPropagation();
          if (isLive) onEnter(at);
          else onScrub(at);
        }}
        // The position goes inline: as a style class it would mint a new rule per value.
        style={{ left: `${leftPct}%` }}
        sx={{
          position: 'absolute',
          top: 0,
          bottom: 0,
          width: 16,
          transform: 'translateX(-50%)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          cursor: 'pointer',
          pointerEvents: 'auto',
        }}
      >
        <Box
          sx={{
            width: '2.5px',
            height: level === 'alarm' ? 17 : 12,
            borderRadius: '2px',
            bgcolor: color,
            boxShadow: `0 0 0 1.5px ${alpha(theme.palette.background.paper, 0.96)}`,
          }}
        />
      </Box>
    </Tooltip>
  );
});

/**
 * Live Rewind timeline bar. See ADR-042.
 *
 * The bar is **always visible, also when live**; live is not a collapsed form, only the speed
 * rests. Rewind is entered with the play button (6 s back from the right end) or by clicking the
 * track (at that time), and left only through the "back to live" button, snapping to the right end,
 * or reaching the end of the window.
 */
export default function RewindBar({
  mode,
  speed,
  playheadMs,
  windowStartMs,
  windowEndMs,
  liveNowMs,
  trackLengthMs,
  spans = [],
  atSpanEnd = false,
  connected = true,
  robotName,
  marks,
  showEventMarks,
  loading,
  onEnter,
  onScrub,
  onPlayPause,
  onSpeed,
  onExit,
  onOpenSettings,
}: RewindBarProps) {
  const { t } = useTranslation('fleet');
  const speedLabelId = useId();
  const theme = useTheme();
  const dark = theme.palette.mode === 'dark';
  const isLive = mode === 'live';
  // Disconnected live: the last frame may remain, but it is not called latest.
  const offline = isLive && !connected;
  const trackRef = useRef<HTMLDivElement | null>(null);

  // The track is a wall-clock span: while live the retention back from now, sliding with it; in
  // rewind the span that stood when rewind was entered.
  const liveSpan = trackLengthMs ?? LIVE_TRACK_SPAN_MS;
  const [trackStart, trackEnd] = useMemo<[number, number]>(() => {
    if (!isLive) return [windowStartMs, windowEndMs];
    const now = liveNowMs ?? 0;
    return [Math.max(0, now - liveSpan), now];
  }, [isLive, windowStartMs, windowEndMs, liveNowMs, liveSpan]);
  const span = Math.max(1, trackEnd - trackStart);
  const ratio = isLive ? 1 : Math.min(1, Math.max(0, (playheadMs - trackStart) / span));
  // Origin the marks and stretches are placed from: the marks' grid, fixed until the recording is
  // read again, so while live only the layer slides and nothing on it re-renders per frame.
  const tickAnchor = marks?.originMs ?? trackStart;
  const layerShift = `translateX(${(-(trackStart - tickAnchor) / span) * 100}%)`;
  const pctOf = (wallMs: number) => ((wallMs - tickAnchor) / span) * 100;
  // While live the recording runs on past its last read, so a stretch still being recorded (its end
  // within the last minute) reaches now.
  const lastSpanEnd = spans.length > 0 ? spans[spans.length - 1].toMs : null;
  const liveReach = isLive ? (liveNowMs === null ? null : Math.floor(liveNowMs / 1000) * 1000) : null;
  const drawnSpans = useMemo(
    () =>
      liveReach === null || lastSpanEnd === null || liveReach <= lastSpanEnd || liveReach - lastSpanEnd > 60_000
        ? spans
        : [...spans.slice(0, -1), { ...spans[spans.length - 1], toMs: liveReach }],
    [spans, liveReach, lastSpanEnd],
  );

  /**
   * Live time held back during rewind, in seconds: how much has actually elapsed since the
   * window snapshot.
   */
  const heldSeconds = useMemo(() => {
    if (isLive || liveNowMs === null) return 0;
    return Math.max(0, Math.round((liveNowMs - windowEndMs) / 1000));
  }, [isLive, liveNowMs, windowEndMs]);

  const seekFromPointer = useCallback(
    (clientX: number) => {
      const rect = trackRef.current?.getBoundingClientRect();
      if (!rect || rect.width === 0) return;
      const at = trackStart + Math.min(1, Math.max(0, (clientX - rect.left) / rect.width)) * span;
      if (isLive) onEnter(at);
      else onScrub(at);
    },
    [trackStart, span, isLive, onEnter, onScrub],
  );

  const handleTrackPointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      e.currentTarget.setPointerCapture(e.pointerId);
      seekFromPointer(e.clientX);
    },
    [seekFromPointer],
  );
  const handleTrackPointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
      // Dragging while live needs only one entry request; there is no loaded window to follow yet.
      if (!isLive) seekFromPointer(e.clientX);
    },
    [isLive, seekFromPointer],
  );

  // Keyboard access with slider semantics (left / right by 5 s); color and position alone are
  // not operable.
  const handleTrackKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
      e.preventDefault();
      const step = e.key === 'ArrowLeft' ? -5_000 : 5_000;
      if (isLive) onEnter(trackEnd + step);
      else onScrub(playheadMs + step);
    },
    [isLive, onEnter, onScrub, playheadMs, trackEnd],
  );

  const liveColor = offline ? theme.palette.text.disabled : theme.palette.success.main;
  const accent = isLive ? liveColor : REWIND_ACCENT;
  const railBg = theme.palette.probe.fillNeutral;

  // Every time on the bar is a wall-clock moment, read in local time, with its date when not today.
  const today = liveNowMs ?? trackEnd;
  const clockOf = (ms: number) => localClockFrom(ms, today);
  const shortOf = (ms: number) => localClockFrom(ms, today, true);
  // Before the first live frame the track has no clock: its ends stand at 0 ms, which local time
  // would read as some hour of 1970.
  const clockless = isLive && liveNowMs === null;

  const badgeText = offline
    ? t('rewind.badge.offline')
    : isLive
    ? t('rewind.badge.live')
    : mode === 'playing'
      ? t('rewind.badge.playing', { time: clockOf(playheadMs), speed })
      : t('rewind.badge.paused', { time: clockOf(playheadMs) });

  return (
    <Box
      data-rewind-bar
      sx={{
        position: 'absolute',
        left: 0,
        right: 0,
        bottom: 0,
        zIndex: 16,
        display: 'flex',
        flexDirection: 'column',
        gap: '9px',
        px: '14px',
        pt: '11px',
        pb: '12px',
        // Translucent panel over the map: the background token with alpha only.
        bgcolor: alpha(theme.palette.background.paper, 0.96),
        borderTop: isLive ? `1px solid ${theme.palette.divider}` : `2px solid ${REWIND_ACCENT}`,
      }}
    >
      {/* ── Track row ── */}
      <Stack direction="row" alignItems="center" spacing="10px">
        <Typography sx={{ fontSize: fs.tag, color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}>
          {clockless ? '—' : t('rewind.windowStart', { time: shortOf(trackStart) })}
        </Typography>
        <Box
          ref={trackRef}
          role="slider"
          tabIndex={0}
          aria-label={t('rewind.scrubAria')}
          aria-valuemin={Math.floor(trackStart / 1000)}
          aria-valuemax={Math.floor(trackEnd / 1000)}
          aria-valuenow={Math.floor((isLive ? trackEnd : playheadMs) / 1000)}
          aria-valuetext={clockless ? '—' : clockOf(isLive ? trackEnd : playheadMs)}
          onPointerDown={handleTrackPointerDown}
          onPointerMove={handleTrackPointerMove}
          onKeyDown={handleTrackKeyDown}
          sx={{
            flex: 1,
            height: 26,
            position: 'relative',
            cursor: 'pointer',
            touchAction: 'none',
            '&:focus-visible': { outline: `2px solid ${accent}`, outlineOffset: 2, borderRadius: '4px' },
          }}
        >
          {/*
           * Rail. Once the recording's stretches are known, the rail is hatched where nothing was
           * recorded and solid where it was; a line marks where a stretch begins. The stretches sit on
           * the marks' layer, so while live only the layer slides.
           */}
          <Box
            data-rewind-rail
            sx={{
              position: 'absolute',
              left: 0,
              right: 0,
              top: 10,
              height: 6,
              borderRadius: '3px',
              overflow: 'hidden',
              ...(drawnSpans.length === 0
                ? { bgcolor: railBg }
                : {
                    background: `repeating-linear-gradient(45deg, ${alpha(theme.palette.text.disabled, 0.35)} 0 2px, transparent 2px 6px)`,
                  }),
            }}
          >
            {/*
             * The stretches carry the played and held colours themselves, so a gap stays hatched:
             * green while live; in rewind the accent up to the playhead, faint past it.
             */}
            <Box sx={{ position: 'absolute', inset: 0 }} style={{ transform: layerShift }}>
              {drawnSpans.map((s) => {
                const cut = isLive ? s.toMs : Math.min(s.toMs, Math.max(s.fromMs, playheadMs));
                const part = (from: number, to: number, color: string, key: string) =>
                  to > from ? (
                    <Box
                      key={key}
                      style={{ left: `${pctOf(from)}%`, width: `${((to - from) / span) * 100}%` }}
                      sx={{ position: 'absolute', top: 0, bottom: 0, bgcolor: color }}
                    />
                  ) : null;
                return (
                  <Box key={`${s.runId}:${s.fromMs}`} data-rewind-span sx={{ display: 'contents' }}>
                    {part(s.fromMs, cut, isLive ? alpha(liveColor, dark ? 0.42 : 0.28) : REWIND_ACCENT, 'played')}
                    {part(cut, s.toMs, alpha(REWIND_ACCENT, 0.3), 'held')}
                  </Box>
                );
              })}
            </Box>
          </Box>
          <Box sx={{ position: 'absolute', inset: 0, zIndex: 3, pointerEvents: 'none' }} style={{ transform: layerShift }}>
            {drawnSpans.map((s, i) => {
              if (i === 0 || s.fromMs < trackStart || s.fromMs > trackEnd) return null;
              const restarted = s.runId !== drawnSpans[i - 1].runId;
              return (
                <Tooltip
                  key={`${s.runId}:${s.fromMs}`}
                  placement="top"
                  title={t(restarted ? 'rewind.runStarted' : 'rewind.recordResumed', { time: clockOf(s.fromMs) })}
                >
                  <Box
                    data-rewind-run-start={restarted ? 'run' : 'resume'}
                    style={{ left: `${pctOf(s.fromMs)}%` }}
                    sx={{
                      position: 'absolute',
                      top: 3,
                      width: 10,
                      height: 20,
                      transform: 'translateX(-50%)',
                      display: 'flex',
                      justifyContent: 'center',
                      pointerEvents: 'auto',
                    }}
                  >
                    <Box sx={{ width: 2, height: '100%', borderRadius: '1px', bgcolor: 'text.secondary' }} />
                  </Box>
                </Tooltip>
              );
            })}
          </Box>
          {/* Played range: over the whole rail only while the recorded stretches are not known. */}
          <Box
            sx={{
              display: drawnSpans.length === 0 ? 'block' : 'none',
              position: 'absolute',
              left: 0,
              width: `${ratio * 100}%`,
              top: 10,
              height: 6,
              borderRadius: '3px',
              bgcolor: isLive ? alpha(liveColor, dark ? 0.42 : 0.28) : REWIND_ACCENT,
            }}
          />
          {/* Held range (handle to right end, rewind only): hatching plus counter */}
          {!isLive && (
            <>
              <Box
                sx={{
                  display: drawnSpans.length === 0 ? 'block' : 'none',
                  position: 'absolute',
                  left: `${ratio * 100}%`,
                  right: 0,
                  top: 10,
                  height: 6,
                  borderRadius: '3px',
                  border: `1px dashed ${alpha(REWIND_ACCENT, 0.55)}`,
                  background: `repeating-linear-gradient(45deg, ${alpha(REWIND_ACCENT, 0.3)} 0 3px, transparent 3px 7px)`,
                  boxSizing: 'border-box',
                }}
              />
              {heldSeconds > 0 && (
                <Typography
                  sx={{
                    position: 'absolute',
                    left: `${(ratio + 1) * 50}%`,
                    top: -2,
                    transform: 'translate(-50%, -100%)',
                    fontSize: fs.micro,
                    fontWeight: 700,
                    color: REWIND_ACCENT,
                    // Opaque chip: the counter floats up onto the bar's top accent
                    // border, so a translucent fill let the border show through the
                    // text. A solid bar-colored fill + accent outline reads as a
                    // labeled tab on the edge instead of overlapping the line.
                    bgcolor: 'background.paper',
                    border: `1px solid ${alpha(REWIND_ACCENT, 0.5)}`,
                    zIndex: 1,
                    px: '5px',
                    py: '1px',
                    borderRadius: '6px',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {t('rewind.heldSeconds', { n: heldSeconds })}
                </Typography>
              )}
            </>
          )}
          {/*
           * Event tick markers (toggleable). While live the track slides every frame; the ticks sit on a
           * layer placed from a fixed anchor and only the layer moves, so a tick re-renders when its own
           * event or label changes, not on every frame.
           */}
          {showEventMarks && marks && (
            <Box sx={{ position: 'absolute', inset: 0, zIndex: 4, pointerEvents: 'none' }} style={{ transform: layerShift }}>
              {marks.buckets.map((bucket) => {
                // A mark stands at its bucket's middle, so one bucket draws in one place whatever it
                // holds; a bucket the track's ends cut stands inside the track, so the bucket still
                // filling with what happens now is not hidden past "now".
                const from = marks.originMs + bucket.index * marks.bucketMs;
                if (from + marks.bucketMs <= trackStart || from >= trackEnd) return null;
                const mid = Math.min(trackEnd, Math.max(trackStart, from + marks.bucketMs / 2));
                const { event } = bucket;
                return (
                  <TickMark
                    key={`${marks.originMs}:${marks.bucketMs}:${bucket.index}`}
                    bucket={bucket}
                    leftPct={pctOf(mid)}
                    who={event.robot_id ? (robotName?.(event.robot_id) ?? null) : null}
                    clock={clockOf(recordedWallMs(event) ?? mid)}
                    isLive={isLive}
                    onEnter={onEnter}
                    onScrub={onScrub}
                    robotName={robotName}
                  />
                );
              })}
            </Box>
          )}
          {/* Live cap (right end) */}
          <Box
            sx={{
              position: 'absolute',
              right: 0,
              top: 4,
              width: '2.5px',
              height: 18,
              borderRadius: '2px',
              bgcolor: offline ? 'text.disabled' : 'success.main',
              zIndex: 5,
            }}
          />
          {/* Playhead handle */}
          <Box
            data-rewind-handle
            sx={{
              position: 'absolute',
              left: `${ratio * 100}%`,
              top: 5.5,
              width: 15,
              height: 15,
              borderRadius: '50%',
              transform: 'translateX(-50%)',
              bgcolor: accent,
              border: `2.5px solid ${theme.palette.background.paper}`,
              boxShadow: 2,
              boxSizing: 'border-box',
              zIndex: 6,
            }}
          />
        </Box>
        {!offline && (
          <Typography
            sx={{
              fontSize: fs.tag,
              fontWeight: 700,
              color: isLive ? 'success.main' : 'probe.textFaint',
              fontVariantNumeric: 'tabular-nums',
              whiteSpace: 'nowrap',
            }}
          >
            {clockless ? '—' : t('rewind.now', { time: shortOf(liveNowMs ?? trackEnd) })}
          </Typography>
        )}
      </Stack>

      {/* ── Control row ── */}
      <Stack direction="row" alignItems="center" spacing="8px">
        <IconButton
          aria-label={isLive ? t('rewind.enterPause') : mode === 'playing' ? t('rewind.pause') : t('rewind.play')}
          disabled={loading}
          onClick={() => (isLive ? onEnter() : onPlayPause())}
          sx={{
            width: 30,
            height: 30,
            borderRadius: '7px',
            border: isLive ? `1px solid ${theme.palette.divider}` : `1px solid ${REWIND_ACCENT}`,
            bgcolor: isLive ? 'transparent' : REWIND_ACCENT,
            color: isLive ? 'text.secondary' : 'common.white',
            '&:hover': { bgcolor: isLive ? 'action.hover' : alpha(REWIND_ACCENT, 0.85) },
          }}
        >
          {isLive || mode === 'playing' ? <PauseIcon sx={{ fontSize: 18 }} /> : <PlayIcon sx={{ fontSize: 18 }} />}
        </IconButton>

        {/*
         * Speed, segmented; rests while live, so even the selected cell is grey then. Orange is the
         * rewind colour. The label says it is playback speed, as "1× 2× 4×" alone reads as the
         * simulation rate.
         */}
        <Typography
          id={speedLabelId}
          sx={{ fontSize: fs.tag, fontWeight: 600, color: 'probe.textFaint', whiteSpace: 'nowrap' }}
        >
          {t('rewind.speedLabel')}
        </Typography>
        <ToggleButtonGroup
          exclusive
          value={speed}
          onChange={(_, value: RewindSpeed | null) => value !== null && onSpeed(value)}
          disabled={isLive}
          aria-labelledby={speedLabelId}
          sx={{
            gap: '2px',
            p: '2px',
            borderRadius: '7px',
            bgcolor: 'probe.bgHover',
            '& .MuiToggleButton-root': {
              px: '8px',
              py: '3px',
              border: 0,
              borderRadius: '5px !important',
              fontSize: fs.tag,
              fontWeight: 700,
              lineHeight: 1.5,
              fontVariantNumeric: 'tabular-nums',
              color: 'text.secondary',
            },
            '& .MuiToggleButton-root.Mui-selected': {
              color: 'common.white',
              bgcolor: REWIND_ACCENT,
              '&:hover': { bgcolor: alpha(REWIND_ACCENT, 0.85) },
            },
            '& .MuiToggleButton-root.Mui-disabled': { color: 'text.disabled' },
            '& .MuiToggleButton-root.Mui-selected.Mui-disabled': { color: 'text.secondary', bgcolor: 'action.selected' },
          }}
        >
          {SPEEDS.map((value) => (
            <ToggleButton key={value} value={value}>
              {value}×
            </ToggleButton>
          ))}
        </ToggleButtonGroup>

        {/* Mode badge */}
        <Stack
          data-rewind-badge
          direction="row"
          alignItems="center"
          sx={{
            height: 25,
            px: '10px',
            gap: '6px',
            flex: 'none',
            whiteSpace: 'nowrap',
            borderRadius: '13px',
            fontSize: fs.label,
            fontWeight: 700,
            fontVariantNumeric: 'tabular-nums',
            ...(offline
              ? {
                  color: 'text.secondary',
                  bgcolor: 'action.hover',
                  border: `1px solid ${theme.palette.divider}`,
                }
              : isLive
              ? {
                  color: 'success.main',
                  bgcolor: alpha(theme.palette.success.main, dark ? 0.16 : 0.09),
                  border: `1px solid ${theme.palette.success.main}`,
                }
              : {
                  color: 'common.white',
                  bgcolor: REWIND_ACCENT,
                  border: `1px solid ${REWIND_ACCENT}`,
                }),
          }}
        >
          {offline ? (
            <OfflineIcon sx={{ fontSize: 13 }} />
          ) : isLive ? (
            <LiveIcon sx={{ fontSize: 13 }} />
          ) : (
            <HistoryIcon sx={{ fontSize: 13 }} />
          )}
          <span>{badgeText}</span>
        </Stack>
        {/*
         * Slot for the "disabled right now" pill: overrides live with the map, so `OffObjectsBadge` portals
         * into this slot. Same geometry as the live badge (height 25, radius 13).
         */}
        <Box data-rewind-off-slot sx={{ display: 'flex', alignItems: 'center', flex: 'none' }} />

        {!isLive && atSpanEnd && (
          <Typography data-rewind-span-end noWrap sx={{ fontSize: fs.label, color: 'text.secondary', minWidth: 0 }}>
            {t('rewind.spanEnded')}
          </Typography>
        )}

        <Box sx={{ flex: 1 }} />

        {!isLive && (
          <Button
            variant="contained"
            onClick={onExit}
            startIcon={<LiveIcon />}
            sx={{ height: 30, flex: 'none', whiteSpace: 'nowrap' }}
          >
            {t('rewind.returnLive')}
          </Button>
        )}

        {/*
         * Gear at the right end opens the retention settings dialog (ADR-056); recording and history
         * retention belong with the rewind range.
         */}
        {onOpenSettings && (
          <Tooltip title={t('fleetSettings.open')}>
            <IconButton
              aria-label={t('fleetSettings.open')}
              data-fleet-settings
              onClick={onOpenSettings}
              sx={{
                width: 30,
                height: 30,
                borderRadius: '7px',
                border: `1px solid ${theme.palette.divider}`,
                color: 'text.secondary',
                flex: 'none',
              }}
            >
              <SettingsIcon sx={{ fontSize: 16 }} />
            </IconButton>
          </Tooltip>
        )}
      </Stack>
    </Box>
  );
}

/** Past-mode overlay: an orange inset frame plus a pill at the top center. */
export function RewindModeOverlay({
  clockText,
  missing = null,
}: {
  clockText: string;
  /** Why the map under it is empty: the frames are on their way, could not be read, or none was recorded then. */
  missing?: 'loading' | 'failed' | 'noRecord' | null;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const dark = theme.palette.mode === 'dark';
  return (
    <>
      <Box
        sx={{
          position: 'absolute',
          inset: 0,
          zIndex: 15,
          pointerEvents: 'none',
          border: `2px solid ${REWIND_ACCENT}`,
          boxShadow: `inset 0 0 0 1px ${alpha(REWIND_ACCENT, dark ? 0.25 : 0.18)}`,
          // The map card's own corner, so the frame traces its edge.
          borderRadius: 2,
        }}
      />
      <Stack
        data-rewind-pill={missing ?? 'frame'}
        direction="row"
        alignItems="center"
        sx={{
          position: 'absolute',
          top: MAP_INSET,
          left: '50%',
          transform: 'translateX(-50%)',
          zIndex: 17,
          // A mode, not a notice: filled rather than edged, in the map surface's shape.
          bgcolor: REWIND_ACCENT,
          color: 'common.white',
          borderRadius: mapSurface.borderRadius,
          px: '12px',
          py: '6px',
          gap: '8px',
          boxShadow: mapSurface.boxShadow,
        }}
      >
        <HistoryIcon sx={{ fontSize: 15 }} />
        <Typography sx={{ fontSize: fs.label, fontWeight: 700, fontVariantNumeric: 'tabular-nums' }}>
          {t('rewind.pill', { time: clockText })}
        </Typography>
        <Typography
          sx={{
            fontSize: fs.tag,
            fontWeight: 600,
            opacity: 0.85,
            pl: '8px',
            borderLeft: `1px solid ${alpha(theme.palette.common.white, 0.4)}`,
          }}
        >
          {t(missing ? `rewind.pillMissing.${missing}` : 'rewind.pillSub')}
        </Typography>
      </Stack>
    </>
  );
}
