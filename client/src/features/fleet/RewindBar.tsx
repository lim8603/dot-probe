import { useCallback, useMemo, useRef } from 'react';
import { Box, ButtonBase, Stack, Tooltip, Typography, alpha, useTheme } from '@mui/material';
import {
  History as HistoryIcon,
  Pause as PauseIcon,
  PlayArrow as PlayIcon,
  Sensors as LiveIcon,
  Settings as SettingsIcon,
  WifiOff as OfflineIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { REWIND_ACCENT, localClock, localShort, rewindClock } from './fleetRewind';
import type { RewindMode, RewindSpeed } from './fleetSlice';
import type { FleetEvent } from './fleetTypes';

/**
 * Live Rewind 타임라인 바 + 과거 모드 오버레이 (B11 슬라이스 2, 시안
 * `AppShell.dc.html` §Live Rewind).
 *
 * 바는 **라이브에서도 상시 보인다**(시안) — 축소형이 아니라 배속만 쉬는
 * 상태다. 되감기 진입은 재생 버튼(우단 −6초) 또는 트랙 클릭(그 시점)이고,
 * 복귀는 파란 "라이브 복귀" 버튼·우단 스냅·창 끝 도달 셋뿐이다.
 */

/** 라이브일 때 트랙이 가정하는 창 길이(ms) — 서버 스트림 보존폭과 맞춘 표시용. */
const LIVE_TRACK_SPAN_MS = 600_000;

/** `h:mm` — 트랙 양끝 라벨 전용(초 생략, 시안). */
function shortClock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  return `${Math.floor(total / 3600)}:${String(Math.floor((total % 3600) / 60)).padStart(2, '0')}`;
}

export interface RewindBarProps {
  mode: RewindMode;
  speed: RewindSpeed;
  playheadMs: number;
  windowStartMs: number;
  windowEndMs: number;
  /** 라이브 최신 sim time — "지금" 라벨·보류 카운터. null 이면 프레임 미수신. */
  liveNowMs: number | null;
  /** 관제 소켓이 붙어 있는가 — 끊기면 라이브 신호(초록 · 「지금」 · 힌트)를 내린다. */
  connected?: boolean;
  /**
   * sim 시각 → 벽시계(epoch ms) 변환 (#119 Master 지시 — 표기는 로컬시간).
   * null 반환 = 벽시계 미상(구 프레임) → sim 시계로 폴백.
   */
  toWall?: (simMs: number) => number | null;
  /** 런타임 robot_id → 화면 이름(serial). 툴팁의 "누가" — UUID 는 안 쓴다 (#119). */
  robotName?: (robotId: string) => string | null;
  /** 트랙에 찍을 이벤트 — 되감기 중엔 창 이벤트, 라이브 중엔 최근 타임라인. */
  events: FleetEvent[];
  showEventMarks: boolean;
  loading: boolean;
  /** live 에서 되감기 진입. `atMs` 지정 시 적재 후 그 시점으로 스크럽. */
  onEnter: (atMs?: number) => void;
  onScrub: (ms: number) => void;
  onPlayPause: () => void;
  onSpeed: (speed: RewindSpeed) => void;
  onExit: () => void;
  /**
   * 바 오른쪽 끝 톱니 → 보존 설정 다이얼로그 (ADR-056 S4, TASK-172). 녹화 보존은
   * 이 바가 하는 일(되감기 범위)과 같은 주제라 여기 둔다. 없으면 톱니를 숨긴다.
   */
  onOpenSettings?: () => void;
}

const SPEEDS: RewindSpeed[] = [1, 2, 4];

export default function RewindBar({
  mode,
  speed,
  playheadMs,
  windowStartMs,
  windowEndMs,
  liveNowMs,
  connected = true,
  toWall,
  robotName,
  events,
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
  const theme = useTheme();
  const dark = theme.palette.mode === 'dark';
  const isLive = mode === 'live';
  // 끊긴 라이브 — 마지막 프레임이 남아 있어도 「최신」이라고 말하지 않는다.
  const offline = isLive && !connected;
  const trackRef = useRef<HTMLDivElement | null>(null);

  // 트랙이 표현하는 창 — 라이브에서는 "지금"을 우단으로 한 표시용 창이다
  // (실제 창은 진입 시 서버에서 읽는다).
  const [trackStart, trackEnd] = useMemo<[number, number]>(() => {
    if (!isLive) return [windowStartMs, windowEndMs];
    const now = liveNowMs ?? 0;
    return [Math.max(0, now - LIVE_TRACK_SPAN_MS), now];
  }, [isLive, windowStartMs, windowEndMs, liveNowMs]);
  const span = Math.max(1, trackEnd - trackStart);
  const ratio = isLive ? 1 : Math.min(1, Math.max(0, (playheadMs - trackStart) / span));

  /** 보류 중인 라이브 프레임(초) — 창 스냅샷 이후 실제로 흘러간 시간. */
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
      // 라이브에서의 드래그는 진입 요청 한 번으로 족하다 — 적재 전이라 따라갈 창이 없다.
      if (!isLive) seekFromPointer(e.clientX);
    },
    [isLive, seekFromPointer],
  );

  // 키보드 접근 — 슬라이더 문법(좌우 5초). 색·위치만으로는 조작 불가하므로.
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

  // 시각 표기 — 로컬시간 우선(#119), 벽시계를 모르면 sim 시계 폴백.
  const clockOf = useCallback(
    (simMs: number) => {
      const wall = toWall?.(simMs) ?? null;
      return wall !== null ? localClock(wall) : rewindClock(simMs);
    },
    [toWall],
  );
  const shortOf = useCallback(
    (simMs: number) => {
      const wall = toWall?.(simMs) ?? null;
      return wall !== null ? localShort(wall) : shortClock(simMs);
    },
    [toWall],
  );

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
        // 지도 위에 뜨는 반투명 판 — 바탕 토큰에 알파만 준다.
        bgcolor: alpha(theme.palette.background.paper, 0.96),
        borderTop: isLive ? `1px solid ${theme.palette.divider}` : `2px solid ${REWIND_ACCENT}`,
      }}
    >
      {/* ── 트랙 행 ── */}
      <Stack direction="row" alignItems="center" spacing="10px">
        <Typography sx={{ fontSize: '10.5px', color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' }}>
          {t('rewind.windowStart', { time: shortOf(trackStart) })}
        </Typography>
        <Box
          ref={trackRef}
          role="slider"
          tabIndex={0}
          aria-label={t('rewind.scrubAria')}
          aria-valuemin={Math.floor(trackStart / 1000)}
          aria-valuemax={Math.floor(trackEnd / 1000)}
          aria-valuenow={Math.floor((isLive ? trackEnd : playheadMs) / 1000)}
          aria-valuetext={clockOf(isLive ? trackEnd : playheadMs)}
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
          {/* 레일 */}
          <Box sx={{ position: 'absolute', left: 0, right: 0, top: 10, height: 6, borderRadius: '3px', bgcolor: railBg }} />
          {/* 재생된 구간 */}
          <Box
            sx={{
              position: 'absolute',
              left: 0,
              width: `${ratio * 100}%`,
              top: 10,
              height: 6,
              borderRadius: '3px',
              bgcolor: isLive ? alpha(liveColor, dark ? 0.42 : 0.28) : REWIND_ACCENT,
            }}
          />
          {/* 보류 구간(핸들→우단, 되감기만) — 해칭 + 카운터 */}
          {!isLive && (
            <>
              <Box
                sx={{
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
                    fontSize: '9.5px',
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
          {/* 이벤트 틱 마커 (#119 — 표시/숨김 토글) */}
          {showEventMarks &&
            events.map((event, index) => {
              const at = event.sim_time_ms;
              if (at < trackStart || at > trackEnd) return null;
              const level =
                event.category === 'Alarm'
                  ? 'error'
                  : event.kind.endsWith('Completed')
                    ? 'success'
                    : 'info';
              const color =
                level === 'error'
                  ? theme.palette.error.main
                  : level === 'success'
                    ? theme.palette.success.main
                    : theme.palette.text.secondary;
              return (
                <Tooltip
                  key={`${at}-${event.kind}-${index}`}
                  placement="top"
                  title={
                    <Box sx={{ textAlign: 'center' }}>
                      <Typography sx={{ fontSize: '11.5px', fontWeight: 700 }}>
                        {[
                          t(`event.${event.kind}`, { defaultValue: event.kind }),
                          event.robot_id ? robotName?.(event.robot_id) : null,
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                      </Typography>
                      <Typography sx={{ fontSize: '10.5px', opacity: 0.8, fontVariantNumeric: 'tabular-nums' }}>
                        {[clockOf(at), event.detail].filter(Boolean).join(' · ')}
                      </Typography>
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
                    sx={{
                      position: 'absolute',
                      left: `${((at - trackStart) / span) * 100}%`,
                      top: 0,
                      bottom: 0,
                      width: 16,
                      transform: 'translateX(-50%)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      zIndex: 4,
                      cursor: 'pointer',
                    }}
                  >
                    <Box
                      sx={{
                        width: '2.5px',
                        height: level === 'error' ? 17 : 12,
                        borderRadius: '2px',
                        bgcolor: color,
                        boxShadow: `0 0 0 1.5px ${alpha(theme.palette.background.paper, 0.96)}`,
                      }}
                    />
                  </Box>
                </Tooltip>
              );
            })}
          {/* 라이브 캡(우단) */}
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
          {/* 플레이헤드 핸들 */}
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
              boxShadow: '0 1px 5px rgba(0,0,0,.35)',
              boxSizing: 'border-box',
              zIndex: 6,
            }}
          />
        </Box>
        {!offline && (
          <Typography
            sx={{
              fontSize: '10.5px',
              fontWeight: 700,
              color: isLive ? 'success.main' : 'probe.textFaint',
              fontVariantNumeric: 'tabular-nums',
              whiteSpace: 'nowrap',
            }}
          >
            {t('rewind.now', { time: shortOf(liveNowMs ?? trackEnd) })}
          </Typography>
        )}
      </Stack>

      {/* ── 컨트롤 행 ── */}
      <Stack direction="row" alignItems="center" spacing="8px">
        <ButtonBase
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
          }}
        >
          {isLive || mode === 'playing' ? <PauseIcon sx={{ fontSize: 18 }} /> : <PlayIcon sx={{ fontSize: 18 }} />}
        </ButtonBase>

        {/* 배속 — 세그먼티드. 라이브에서는 비활성(시안 opacity .4). */}
        <Stack
          direction="row"
          role="group"
          aria-label={t('rewind.speedAria')}
          sx={{
            gap: '2px',
            p: '2px',
            borderRadius: '7px',
            bgcolor: 'probe.bgHover',
            opacity: isLive ? 0.4 : 1,
            pointerEvents: isLive ? 'none' : 'auto',
          }}
        >
          {SPEEDS.map((value) => (
            <ButtonBase
              key={value}
              aria-pressed={speed === value}
              onClick={() => onSpeed(value)}
              sx={{
                px: '8px',
                py: '3px',
                borderRadius: '5px',
                fontSize: '11px',
                fontWeight: 700,
                fontVariantNumeric: 'tabular-nums',
                // 라이브는 배속이 쉬는 상태라 고른 칸도 회색이다 — 주황은 되감기의 색.
                color: speed === value && !isLive ? 'common.white' : 'text.secondary',
                bgcolor: speed === value ? (isLive ? 'action.selected' : REWIND_ACCENT) : 'transparent',
              }}
            >
              {value}×
            </ButtonBase>
          ))}
        </Stack>

        {/* 모드 배지 */}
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
            fontSize: '11.5px',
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
        {/* 「지금 꺼진 것」 알약 버튼의 자리(🧭 5차) — 오버라이드는 맵이 들고 있어 `OffObjectsBadge` 가
            포털로 여기 들어온다. 라이브 배지와 같은 기하(높이 25 · radius 13). */}
        <Box data-rewind-off-slot sx={{ display: 'flex', alignItems: 'center', flex: 'none' }} />

        {isLive ? (
          <Typography noWrap sx={{ flex: 1, minWidth: 0, textAlign: 'right', fontSize: '11.5px', color: 'probe.textFaint' }}>
            {offline ? '' : t('rewind.liveHint')}
          </Typography>
        ) : (
          <Box sx={{ flex: 1 }} />
        )}

        {!isLive && (
          <ButtonBase
            onClick={onExit}
            sx={{
              height: 30,
              px: '13px',
              borderRadius: '7px',
              fontSize: '12.5px',
              fontWeight: 700,
              color: 'primary.contrastText',
              bgcolor: 'primary.main',
              boxShadow: '0 1px 4px rgba(0,0,0,.18)',
              gap: '6px',
              flex: 'none',
              whiteSpace: 'nowrap',
            }}
          >
            <LiveIcon sx={{ fontSize: 14 }} />
            {t('rewind.returnLive')}
          </ButtonBase>
        )}

        {/* 오른쪽 끝 톱니 → 보존 설정 다이얼로그 (ADR-056 S4). 녹화·이력 보존이
            되감기 범위와 같은 맥락이라 이 바에 둔다 (Master #170). */}
        {onOpenSettings && (
          <Tooltip title={t('retention.open')}>
            <ButtonBase
              aria-label={t('retention.open')}
              data-retention-settings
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
            </ButtonBase>
          </Tooltip>
        )}
      </Stack>
    </Box>
  );
}

/** 과거 모드 오버레이 — 주황 프레임(inset 테두리) + 상단 중앙 필 (시안 §모드 신호). */
export function RewindModeOverlay({ clockText }: { clockText: string }) {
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
          borderRadius: '10px',
        }}
      />
      <Stack
        data-rewind-pill
        direction="row"
        alignItems="center"
        sx={{
          position: 'absolute',
          top: 14,
          left: '50%',
          transform: 'translateX(-50%)',
          zIndex: 17,
          bgcolor: REWIND_ACCENT,
          color: 'common.white',
          borderRadius: '9px',
          px: '12px',
          py: '6px',
          gap: '8px',
          boxShadow: '0 4px 14px rgba(0,0,0,.24)',
        }}
      >
        <HistoryIcon sx={{ fontSize: 15 }} />
        <Typography sx={{ fontSize: '12.5px', fontWeight: 700, fontVariantNumeric: 'tabular-nums' }}>
          {t('rewind.pill', { time: clockText })}
        </Typography>
        <Typography
          sx={{
            fontSize: '10.5px',
            fontWeight: 600,
            opacity: 0.85,
            pl: '8px',
            borderLeft: '1px solid rgba(255,255,255,.4)',
          }}
        >
          {t('rewind.pillSub')}
        </Typography>
      </Stack>
    </>
  );
}
