import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Autocomplete,
  Box,
  Chip,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { visuallyHidden } from '@mui/utils';
import { useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { currentAuthToken } from '../../api/client';
import type { EquipmentLiveState, RobotMarker, ZoneOccupancy } from '../layout/LayoutCanvas';
import FleetMap from './FleetMap';
import OperationsPanel from './OperationsPanel';
import OrderDialog from './OrderDialog';
import RetentionSettings from './RetentionSettings';
import {
  alarmsAcknowledged,
  displayPose,
  feedFilterChanged,
  filterRoster,
  filterTimeline,
  matchRobot,
  poseSource,
  rewindAdvanced,
  rewindEventMarksToggled,
  rewindExited,
  rewindFrame,
  rewindLoadFailed,
  rewindLoadStarted,
  rewindEntered,
  rewindModeSet,
  rewindScrubbed,
  rewindSpeedSet,
  rewindWindowLoaded,
  robotLabel,
  robotSelected,
  robotsSelectors,
  statusFilterToggled,
  seedPoseCleared,
  seedPoseSet,
  timelineCleared,
  timelineSeeded,
  opsCountsLoaded,
  opsMoreReset,
  opsMoreLoading,
  opsMorePageLoaded,
  opsMoreFailed,
  TIMELINE_LIMIT,
  type FeedFilter,
  type RewindSpeed,
} from './fleetSlice';
import { computeFleetKpi, recentAlarms } from './fleetKpi';
import KpiStrip from './KpiStrip';
import { opsPanelCollapseToggled } from '../ui/uiSlice';
import {
  fetchRewindManifest,
  fetchRewindWindow,
  frameAt,
  localClock,
  rewindClock,
  rewindUrlFrom,
  timelineFromManifest,
} from './fleetRewind';
import RewindBar, { RewindModeOverlay } from './RewindBar';
import { connectFleetSocket, FLEET_WS_URL } from './fleetSocket';
import {
  timelineBaseFrom,
  fetchTimelineSummary,
  fetchTimelineThroughput,
  fetchTimelineList,
  foldSeverityCounts,
  opsRowToEvent,
} from './fleetOpsHistory';
import { useLiveSolutions } from './useLiveSolutions';
import { useSeedPoses } from './useSeedPoses';
import { robotTopAlarm } from './robotStatus';
import { toRobotStatus, type ConnectionStatus, type Pose, type Robot, type TimelineThroughput } from './fleetTypes';
import { fs } from '../../theme/tokens';

const CONN_DOT: Record<ConnectionStatus, string> = {
  connected: 'success.main',
  connecting: 'warning.main',
  disconnected: 'text.disabled',
};

/**
 * 관제 뷰 (ui_spec §3.2) — 라이브 셀렉터 + 실시간 맵 + 운영 현황 패널.
 *
 * 맵과 패널은 **같은 WS 프레임**을 읽는다: 로봇은 두 곳 모두에서 현재 상태로,
 * 이벤트는 패널에서만 시간축으로. 프레임을 두 번 파싱하거나 상태를 두 벌 두면
 * 맵의 로봇 색과 로스터의 상태 칩이 어긋나는 순간이 생긴다.
 */
export default function FleetView() {
  const { t } = useTranslation('fleet');
  const dispatch = useAppDispatch();
  const robots = useAppSelector(robotsSelectors.selectAll);
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const simTimeMs = useAppSelector((s) => s.fleet.simTimeMs);
  const wallTimeMs = useAppSelector((s) => s.fleet.wallTimeMs);
  const timeline = useAppSelector((s) => s.fleet.timeline);
  const missions = useAppSelector((s) => s.fleet.missions);
  const orders = useAppSelector((s) => s.fleet.orders);
  const unreadAlarms = useAppSelector((s) => s.fleet.unreadAlarms);
  const feedFilter = useAppSelector((s) => s.fleet.feedFilter);
  const statusFilter = useAppSelector((s) => s.fleet.statusFilter);
  const selectedRobotId = useAppSelector((s) => s.fleet.selectedRobotId);
  const liveZones = useAppSelector((s) => s.fleet.zones);
  const liveChargers = useAppSelector((s) => s.fleet.chargers);
  const liveAlarms = useAppSelector((s) => s.fleet.alarms);
  const opsCounts = useAppSelector((s) => s.fleet.opsCounts);
  const opsMore = useAppSelector((s) => s.fleet.opsMore);
  const rewind = useAppSelector((s) => s.fleet.rewind);
  // 되감기 중 표시 원천 — null 이면 라이브(팬아웃 그대로).
  const frame = useAppSelector(rewindFrame);

  // `/fleet?robot=<id|serial>` — 기준정보 인스턴스 패널 "운영" 딥링크의 착지
  // (TASK-153 ②). 기준정보는 serial 로 부르고 관제 내부 링크는 runtime id 라
  // 둘 다 받는다(B3).
  const [searchParams] = useSearchParams();
  const focusKey = searchParams.get('robot');

  const { lives } = useLiveSolutions();
  // 운영자가 고른 라이브. 아무것도 고르지 않았거나 고른 라이브가 목록에서
  // 사라지면 첫 항목으로 떨어진다 — 관제는 로그인 후 기본 뷰라(BR-CLI-01)
  // 매번 고르게 만들 자리가 아니다. 파생값이라 effect 로 동기화하지 않는다.
  const [pickedId, setPickedId] = useState<string | null>(null);
  const live = lives.find((l) => l.id === pickedId) ?? lives[0] ?? null;

  // [+ 주문 추가] → SW 업데이트 주문 다이얼로그 (TASK-064 ④-d). 성공하면
  // 운영 현황 위에 한 줄 알림(시안).
  const [orderOpen, setOrderOpen] = useState(false);
  const [orderNotice, setOrderNotice] = useState<string | null>(null);
  // 되감기 바 톱니 → 보존 설정 다이얼로그 (ADR-056 S4).
  const [retentionOpen, setRetentionOpen] = useState(false);

  // WS 구독 — **관제할 라이브가 있을 때만** 연결한다.
  //
  // 라이브 셀렉터가 "해당 관제 서버 연결"을 정한다(ui_spec §3.2.0). 그런데 WS
  // 주소는 아직 고정 상수라, 라이브가 없어도 연결이 살아 있으면 화면이 서로
  // 다른 말을 한다 — "가동 중인 라이브가 없습니다" 옆에 "연결됨 · 로봇 2대".
  // 라이브별 관제 서버 주소는 계약에 아직 없으므로(단일 관제 서버 가정),
  // 지금은 최소한 **관제 대상이 없으면 연결하지 않는다**로 모순을 없앤다.
  //
  // 토큰은 값이 아니라 **공급자**로 넘긴다(#112): 소켓은 만료 시 스스로
  // 재발급·재연결하는데, 연결 시점의 토큰을 붙잡아 두면 그 재연결이 이미
  // 폐기된 토큰으로 다시 거절당한다.
  useEffect(() => {
    if (!live) return undefined;
    return connectFleetSocket(dispatch, FLEET_WS_URL, currentAuthToken);
  }, [dispatch, live]);

  // 딥링크 대상은 도착한 프레임에서 해석한다 — 로봇이 아직 안 왔으면 null.
  const focusRobot = useMemo(() => matchRobot(robots, focusKey), [robots, focusKey]);
  useEffect(() => {
    if (focusRobot) dispatch(robotSelected(focusRobot.robotId));
  }, [focusRobot, dispatch]);

  // 저장된 초기 위치를 불러온다 (#113 A4-b). 기준정보에서 지정해 둔 시드가
  // 관제에서 처음으로 소비되는 지점이다 — 0021 마이그레이션이 "소비처 = 관제
  // 맵"이라 적어 둔 자리가 그동안 비어 있었다.
  const seedStore = useSeedPoses(Boolean(live));

  // serial 로 이어 붙인다. 프레임이 먼저 오고 시드가 나중에 올 수도, 그 반대일
  // 수도 있어 양쪽이 갖춰졌을 때 한 번 반영한다. 이미 같은 값이면 건너뛴다 —
  // 5 Hz 프레임마다 dispatch 하면 스토어가 쉬지 않고 흔들린다.
  useEffect(() => {
    if (seedStore.entries.size === 0) return;
    for (const robot of robots) {
      const serial = robot.serialNumber;
      if (!serial) continue;
      const stored = seedStore.entries.get(serial)?.pose ?? null;
      if (stored === null) continue;
      const current = robot.seedPose;
      if (current && current.x === stored.x && current.y === stored.y && current.theta === stored.theta) {
        continue;
      }
      dispatch(seedPoseSet({ robotId: robot.robotId, pose: stored }));
    }
  }, [robots, seedStore.entries, dispatch]);

  // ── Live Rewind (B11 슬라이스 2) ──────────────────────────────────────
  //
  // 되감기 중 화면의 모든 실시간 표면(마커·로스터·존·충전기·임무·피드)은
  // 라이브 엔티티가 아니라 **재생 프레임**을 읽는다. 라이브 프레임은 계속
  // 도착해 엔티티를 갱신하지만 표시 원천이 아니므로 화면은 흔들리지 않고,
  // 라이브 복귀는 원천을 되돌리는 것뿐이라 즉시 최신으로 재동기된다.
  const rewindTrail = useMemo<Array<[number, number]>>(() => {
    if (!frame || !selectedRobotId) return [];
    // 창 프레임에서 재생 시점까지의 실측 위치를 되짚는다(선택 로봇만) —
    // 라이브 궤적과 같은 최소 이동 필터.
    const points: Array<[number, number]> = [];
    for (const past of rewind.frames) {
      if (past.t > rewind.playheadMs) break;
      const robot = past.update.robots.find((r) => r.robot_id === selectedRobotId);
      if (!robot?.localized) continue;
      const last = points[points.length - 1];
      if (last && (robot.x - last[0]) ** 2 + (robot.y - last[1]) ** 2 < 0.15 ** 2) continue;
      points.push([robot.x, robot.y]);
    }
    return points.length > 1 ? points : [];
  }, [frame, selectedRobotId, rewind.frames, rewind.playheadMs]);

  const rewindRobots = useMemo<Robot[]>(() => {
    if (!frame) return [];
    return frame.update.robots.map((r) => ({
      robotId: r.robot_id,
      serialNumber: r.serial_number ?? null,
      livePose: r.localized ? { x: r.x, y: r.y, theta: r.theta } : null,
      seedPose: null,
      lastFrameMs: frame.t,
      status: toRobotStatus(r.status),
      battery: r.battery,
      velocity: typeof r.velocity === 'number' ? r.velocity : null,
      mode: r.mode,
      currentTask: r.current_task ?? null,
      route: Array.isArray(r.route) ? r.route : [],
      trail: r.robot_id === selectedRobotId ? rewindTrail : [],
    }));
  }, [frame, selectedRobotId, rewindTrail]);

  const displayRobots = frame ? rewindRobots : robots;
  const displayZones = frame ? frame.update.zones : liveZones;
  const displayChargers = frame ? frame.update.chargers : liveChargers;
  const displayMissions = frame ? frame.update.missions : missions;
  // 되감기 중에는 주문도 그 시점 프레임을 읽는다. 프레임이 주문을 싣기 전에
  // 기록된 창은 `orders` 가 없으므로 빈 배열로 접는다 (과거 프레임 호환).
  const displayOrders = frame ? (frame.update.orders ?? []) : orders;
  // 상시 활성 알람(B20) — 알람 탭 「활성」 필터의 원천. 되감기 프레임엔 없을 수
  // 있어(분리 이전) 빈 배열로 접는다.
  const displayAlarms = useMemo(
    () => (frame ? (frame.update.alarms ?? []) : liveAlarms),
    [frame, liveAlarms],
  );

  // 되감기 피드 — 재생 시점까지의 이벤트(최신순). 초과분은 "아직 일어나지
  // 않음" 배너의 숫자가 된다(시안 hidden-ahead).
  const rewindPast = useMemo(
    () => (frame ? rewind.events.filter((e) => e.sim_time_ms <= rewind.playheadMs) : null),
    [frame, rewind.events, rewind.playheadMs],
  );
  const displayTimeline = useMemo(
    // 라이브와 같은 상한 — 되감기 창은 이벤트가 수백 건이라 전부 DOM 에 세우면
    // 피드가 통째로 무거워진다(표시는 최근분, 시간축 앵커는 타임라인 바가 담당).
    // 라이브에서는 「더 보기」로 당긴 오늘 older 를 뒤에 잇는다(ADR-056 S2b) —
    // 최신순 유지, 다 당기면 카운트=목록 일치.
    () =>
      rewindPast
        ? [...rewindPast.slice(-TIMELINE_LIMIT)].reverse()
        : opsMore.older.length === 0
          ? timeline
          : [...timeline, ...opsMore.older].sort((a, b) => b.sim_time_ms - a.sim_time_ms),
    [rewindPast, timeline, opsMore.older],
  );
  const hiddenAhead = rewindPast ? rewind.events.length - rewindPast.length : 0;

  /**
   * sim 시각 → 벽시계(epoch ms). 되감기 중엔 재생 프레임의 기록 시각을,
   * 라이브 중엔 최신 프레임을 앵커로 쓴다(오프셋은 1× 가정의 표시 근사).
   * 벽시계가 없는 구 프레임이면 null — 표기는 sim 시계로 폴백.
   */
  const toWall = useCallback(
    (simMs: number): number | null => {
      if (rewind.frames.length > 0) {
        const anchor = frameAt(rewind.frames, simMs);
        const wall = anchor?.update.wall_time_ms;
        if (anchor && typeof wall === 'number' && wall > 0) return wall + (simMs - anchor.t);
      }
      if (wallTimeMs !== null && simTimeMs !== null) return wallTimeMs + (simMs - simTimeMs);
      return null;
    },
    [rewind.frames, wallTimeMs, simTimeMs],
  );

  /** 재생 시각 표기 — 로컬시간 우선(#119 Master 지시), 없으면 sim 시계. */
  const playClock = useMemo(() => {
    if (!frame) return null;
    const wall = toWall(rewind.playheadMs);
    return wall !== null ? localClock(wall) : rewindClock(rewind.playheadMs);
  }, [frame, toWall, rewind.playheadMs]);

  const rewindUrl = useMemo(() => rewindUrlFrom(FLEET_WS_URL), []);
  // manifest 가 준 창 길이(초) — 서버가 계약으로 말한 값을 그대로 쓴다.
  const rewindSpanSecs = useRef(30);
  const simTimeRef = useRef(simTimeMs);
  useEffect(() => {
    simTimeRef.current = simTimeMs;
  }, [simTimeMs]);

  // 접속 시 실 녹화 히스토리로 타임라인을 **1회** 시드한다 (#169 이월). 첫
  // 프레임이 와 sim 시각이 서면, 그 시각에서 max_span 만큼 뒤까지의 녹화 창을
  // 받아 얹는다 — 접속 전 알람도 카운트·재생바 마커에 든다. 배지는 안 올린다
  // (리듀서). 503(녹화 미구성)이나 그 밖의 실패는 조용히 넘어간다 — 시드는
  // 선택 기능이지 오류 경로가 아니다(monitoring-timeline-axis-raw-data).
  const seededRef = useRef(false);
  useEffect(() => {
    if (!live) {
      seededRef.current = false; // 라이브가 바뀌면 다음 접속에서 다시 시드
      return;
    }
    if (seededRef.current || simTimeMs === null) return;
    seededRef.current = true;
    const token = currentAuthToken();
    if (!token) return;
    const atMs = simTimeMs;
    fetchRewindManifest(rewindUrl, token)
      .then((manifest) => fetchRewindWindow(rewindUrl, token, atMs, manifest.max_span_secs))
      .then((window) => dispatch(timelineSeeded(window.events)))
      .catch(() => {
        // 녹화 미구성(503) 등 — 조용히 스킵.
      });
  }, [live, simTimeMs, rewindUrl, dispatch]);

  // 오늘 심각/경고/정보 카운트를 서버 집계에서 받는다 (ADR-056 S2). 창이
  // 시간(달력일)이라 세션 내내 누적하지 않는다 — 클라 200-cap 파생 대체.
  // 접속 시 1회 + 15초 주기로 갱신하고, 503/실패면 `null`(패널이 200-cap 파생
  // 으로 폴백). "오늘"은 벽시계라 sim 시각을 기다리지 않는다.
  const opsBase = useMemo(() => timelineBaseFrom(FLEET_WS_URL), []);
  // 시간축 KPI(오늘 완료 수) — 순간 KPI 와 달리 서버 집계라 스트립에 별도로 싣는다.
  // 창이 달력일이라 라이브 전용(되감기 스크럽 무관), 같은 15초 주기로 갱신한다.
  const [throughput, setThroughput] = useState<TimelineThroughput | null>(null);
  // 주기 갱신과 알람 즉시 갱신이 겹칠 수 있다 — 늦게 보낸 요청이 먼저 돌아오면
  // 옛 값이 새 값을 덮으므로, 요청마다 번호를 매겨 최신 것만 반영한다.
  const opsSeqRef = useRef(0);
  const refreshOpsCounts = useCallback(() => {
    const token = currentAuthToken();
    if (!token) return;
    const seq = ++opsSeqRef.current;
    const stale = () => seq !== opsSeqRef.current;
    fetchTimelineSummary(opsBase, token)
      .then((summary) => {
        if (!stale()) dispatch(opsCountsLoaded(foldSeverityCounts(summary)));
      })
      .catch(() => {
        if (!stale()) dispatch(opsCountsLoaded(null));
      });
    fetchTimelineThroughput(opsBase, token)
      .then((next) => {
        if (!stale()) setThroughput(next);
      })
      .catch(() => {
        if (!stale()) setThroughput(null);
      });
  }, [opsBase, dispatch]);
  useEffect(() => {
    if (!live) {
      // 번호를 올려 아직 날아오고 있는 응답을 버린다 — 라이브를 벗어난 뒤
      // 늦게 도착한 카운트가 비움을 덮지 않게.
      opsSeqRef.current += 1;
      dispatch(opsCountsLoaded(null));
      return undefined;
    }
    refreshOpsCounts();
    const timer = setInterval(refreshOpsCounts, 15_000);
    return () => clearInterval(timer);
  }, [live, refreshOpsCounts, dispatch]);
  // 새 알람이 들어오면(미읽음 증가) 즉시 다시 센다 — 15초를 기다리지 않는다.
  const prevUnreadRef = useRef(0);
  useEffect(() => {
    if (unreadAlarms > prevUnreadRef.current) refreshOpsCounts();
    prevUnreadRef.current = unreadAlarms;
  }, [unreadAlarms, refreshOpsCounts]);

  // 오늘 목록 「더 보기」 (ADR-056 S2b) — `timeline`(최근) 뒤 오늘 이벤트를 서버에서
  // 페이지로 당겨 얹는다. `nextCursor` 를 ref 로 들어(효과 재생성 없이) 다음 페이지를
  // 잇고, 다 당기면 `exhausted`. 카운트=목록은 다 당긴 시점에 완전히 맞는다.
  const opsCursorRef = useRef<number | null>(null);
  useEffect(() => {
    opsCursorRef.current = opsMore.nextCursor;
  }, [opsMore.nextCursor]);
  const loadMoreOps = useCallback(() => {
    const token = currentAuthToken();
    if (!token) return;
    dispatch(opsMoreLoading());
    fetchTimelineList(opsBase, token, {
      cursor: opsCursorRef.current ?? undefined,
      limit: 100,
    })
      .then((page) =>
        dispatch(
          opsMorePageLoaded({
            rows: page.rows.map(opsRowToEvent),
            nextCursor: page.next_cursor ?? null,
          }),
        ),
      )
      .catch(() => dispatch(opsMoreFailed()));
  }, [opsBase, dispatch]);
  // 접속 시 누적을 비우고 첫 페이지를 1회 당긴다(커서 확보 + 최근과 서버의 틈 메움).
  useEffect(() => {
    if (!live) {
      dispatch(opsMoreReset());
    }
  }, [live, dispatch]);
  const opsInitRef = useRef(false);
  useEffect(() => {
    if (!live) {
      opsInitRef.current = false;
      return;
    }
    if (opsInitRef.current) return;
    opsInitRef.current = true;
    loadMoreOps();
  }, [live, loadMoreOps]);

  /**
   * 진입 = manifest 한 장 (ADR-042 ③ — "재생 전에 전체를 받는" 경로는 이제
   * 없다). 타임라인이 서면 프레임 창은 아래 프리페치 효과가 채운다.
   */
  const enterRewind = useCallback(
    (atMs?: number) => {
      const token = currentAuthToken();
      if (!token) return;
      dispatch(rewindLoadStarted());
      fetchRewindManifest(rewindUrl, token)
        .then((manifest) => {
          rewindSpanSecs.current = manifest.default_span_secs;
          // 봉인 세그먼트가 아직 없으면(기동 후 첫 회전 전) 라이브 꼬리
          // 보존폭을 가정한 표시 창으로 폴백한다.
          const timeline = timelineFromManifest(manifest, simTimeRef.current, 600_000);
          if (!timeline) {
            dispatch(rewindLoadFailed('unavailable'));
            return;
          }
          dispatch(rewindEntered({ fromMs: timeline.fromMs, toMs: timeline.toMs, atMs }));
        })
        .catch((error: unknown) => {
          const unavailable = error instanceof Error && error.message === 'rewind:503';
          dispatch(rewindLoadFailed(unavailable ? 'unavailable' : 'error'));
        });
    },
    [dispatch, rewindUrl],
  );

  /**
   * 재생기 프리페치 — 헤드가 버퍼 밖이거나 앞 여유가 얇아지면 헤드 주변
   * 창을 서버에서 당겨 버퍼를 통째로 교체한다(시킹은 서버가 한다). 같은
   * 시작점 재요청은 키로 거른다 — 녹화 공백(일시정지 구간)에서 빈 응답을
   * 두고 무한 재요청하지 않기 위해서다.
   */
  const windowFetchRef = useRef<{ key: number; inFlight: boolean }>({ key: -1, inFlight: false });
  useEffect(() => {
    if (rewind.mode === 'live') {
      windowFetchRef.current = { key: -1, inFlight: false };
      return;
    }
    const { frames, playheadMs, windowStartMs, windowEndMs } = rewind;
    const spanMs = rewindSpanSecs.current * 1_000;
    const bufferFrom = frames.length > 0 ? frames[0].t : null;
    const bufferTo = frames.length > 0 ? frames[frames.length - 1].t : null;
    // 버퍼가 녹화 우단까지 닿았으면 앞쪽으로 더 받을 것이 없다.
    const atEdge = bufferTo !== null && bufferTo >= windowEndMs - 1_000;
    const margin = Math.min(10_000, spanMs / 3);
    const covered =
      bufferFrom !== null &&
      playheadMs >= bufferFrom &&
      (atEdge || (bufferTo !== null && playheadMs + margin <= bufferTo));
    if (covered || windowFetchRef.current.inFlight) return;
    // 헤드 직전 프레임이 앵커다 — 5초 프리롤로 뒤쪽 스크럽 여유를 같이 담는다.
    const at = Math.max(windowStartMs, playheadMs - 5_000);
    const key = Math.floor(at / 1_000);
    if (windowFetchRef.current.key === key) return;
    const token = currentAuthToken();
    if (!token) return;
    windowFetchRef.current = { key, inFlight: true };
    fetchRewindWindow(rewindUrl, token, at, rewindSpanSecs.current)
      .then((window) => {
        windowFetchRef.current.inFlight = false;
        dispatch(rewindWindowLoaded(window));
      })
      .catch((error: unknown) => {
        windowFetchRef.current.inFlight = false;
        const unavailable = error instanceof Error && error.message === 'rewind:503';
        dispatch(rewindLoadFailed(unavailable ? 'unavailable' : 'error'));
      });
  }, [rewind, rewindUrl, dispatch]);

  // 재생 드라이버 — 250ms 틱(시안). 배속 곱은 리듀서가 한다.
  useEffect(() => {
    if (rewind.mode !== 'playing') return undefined;
    const timer = setInterval(() => dispatch(rewindAdvanced(250)), 250);
    return () => clearInterval(timer);
  }, [rewind.mode, dispatch]);

  // 맵 마커 — 표시 위치가 있는 로봇만 (source !== 'unknown' 이 'live'|'seed' 로 좁혀짐).
  const markers = useMemo<RobotMarker[]>(
    () =>
      displayRobots.flatMap((robot) => {
        const pose = displayPose(robot);
        const source = poseSource(robot);
        if (!pose || source === 'unknown') return [];
        return [
          {
            robotId: robot.robotId,
            label: robotLabel(robot),
            x: pose.x,
            y: pose.y,
            theta: pose.theta,
            source,
            status: robot.status,
            // 프레임이 싣고 온 실효값 (ADR-068). `undefined` 는 이 필드 이전에
            // 녹화된 되감기 세그먼트라 사용 중으로 읽는다.
            inService: robot.enabled !== false,
          },
        ];
      }),
    [displayRobots],
  );

  // 팝업이 쓰는 전체 상태 — 마커는 표시에 필요한 것만 담으므로 배터리·모드가 없다.
  const selectedRobot = useMemo(
    () => displayRobots.find((r) => r.robotId === selectedRobotId) ?? null,
    [displayRobots, selectedRobotId],
  );
  const selectedRobotAlarm = useMemo(
    () => (selectedRobot ? robotTopAlarm(displayAlarms, selectedRobot.robotId) : null),
    [displayAlarms, selectedRobot],
  );

  // 존 점유 (B11) — WS 프레임의 로봇 id 를 화면 이름(serial 우선)으로 풀어
  // 점유 칩 문구까지 여기서 만든다. 재실이 예약보다 우선한다(한 존에 둘 다
  // 있으면 재실이 운영자에게 더 급한 사실이다).
  const zoneStates = useMemo<Record<string, ZoneOccupancy>>(() => {
    const nameOf = (id: string) => {
      const robot = displayRobots.find((r) => r.robotId === id);
      return robot?.serialNumber ?? id.slice(0, 8);
    };
    const out: Record<string, ZoneOccupancy> = {};
    for (const zone of displayZones) {
      const occupied = zone.occupants.length > 0;
      const ids = occupied ? zone.occupants : zone.reserved;
      if (ids.length === 0) continue;
      out[zone.zone_id] = {
        kind: occupied ? 'occupied' : 'reserved',
        label: t(`zoneState.${occupied ? 'occupied' : 'reserved'}`, {
          names: ids.map(nameOf).join(' · '),
        }),
      };
    }
    return out;
  }, [displayZones, displayRobots, t]);

  // 설비(충전기) 상태 (B11) — 서버 `ChargerStatus` 어휘를 캔버스의 시각 상태로.
  const equipmentStates = useMemo<Record<string, EquipmentLiveState>>(() => {
    const kind: Record<string, EquipmentLiveState> = {
      Charging: 'inUse',
      Reserved: 'reserved',
      Available: 'available',
      Fault: 'fault',
      Offline: 'offline',
    };
    const out: Record<string, EquipmentLiveState> = {};
    for (const charger of displayChargers) {
      out[charger.charger_id] = kind[charger.status] ?? 'offline';
    }
    return out;
  }, [displayChargers]);

  const visibleEvents = useMemo(
    () => filterTimeline(displayTimeline, feedFilter, statusFilter),
    [displayTimeline, feedFilter, statusFilter],
  );
  const visibleRobots = useMemo(
    () => filterRoster(displayRobots, statusFilter),
    [displayRobots, statusFilter],
  );

  // ── 헤더 KPI/알람 스트립 (이월 B19 + B11 KPI) ─────────────────────────────
  //
  // 되감기 중에도 `display*` 를 읽으므로 스트립이 그 시점 값을 말한다 — 표시
  // 원천을 하나로 둔 #119 의 규율이 여기서 공짜로 따라온다.
  const opsPanelCollapsed = useAppSelector((s) => s.ui.opsPanelCollapsed);
  const kpi = useMemo(
    () => computeFleetKpi(displayRobots, displayMissions, displayZones, displayChargers),
    [displayRobots, displayMissions, displayZones, displayChargers],
  );
  // 알람의 "지금"은 라이브면 최신 프레임, 되감기면 재생 시각이다.
  const stripNowMs = frame ? rewind.playheadMs : simTimeMs;
  const stripAlarms = useMemo(
    () => recentAlarms(displayTimeline, stripNowMs),
    [displayTimeline, stripNowMs],
  );
  const stripTimeOf = useCallback(
    (simMs: number) => {
      const wall = toWall(simMs);
      return wall !== null ? localClock(wall) : `${(simMs / 1000).toFixed(1)}s`;
    },
    [toWall],
  );
  const stripRobotName = useCallback(
    (robotId: string) => displayRobots.find((r) => r.robotId === robotId)?.serialNumber ?? null,
    [displayRobots],
  );

  // ── 초기 위치 지정 (#113 A4-b) ────────────────────────────────────────────
  //
  // 제스처는 두 클릭이다: 첫 클릭이 위치, 둘째 클릭이 **바라보는 방향**. 각도를
  // 숫자로 입력받지 않는 이유는 라디안이든 도이든 지도를 보며 머릿속으로
  // 변환해야 하기 때문이고, 드래그가 아니라 두 번째 클릭인 이유는 OL 의 팬
  // 제스처와 겹치지 않아 배선이 단순해서다.
  const [seeding, setSeeding] = useState<{ robotId: string; label: string; anchor: Pose | null } | null>(null);
  const [seedError, setSeedError] = useState<string | null>(null);

  const startSeeding = useCallback(() => {
    if (!selectedRobot) return;
    setSeedError(null);
    setSeeding({
      robotId: selectedRobot.robotId,
      label: robotLabel(selectedRobot),
      anchor: null,
    });
  }, [selectedRobot]);

  const cancelSeeding = useCallback(() => setSeeding(null), []);

  // 저장은 serial 로 한다 — 기준정보의 로봇 개체와 관제의 런타임 로봇을 잇는
  // 유일한 열쇠다(#109 B3). serial 이 없는 로봇은 저장할 자리가 없다.
  const persistSeed = useCallback(
    async (robotId: string, pose: Pose | null) => {
      const robot = robots.find((r) => r.robotId === robotId);
      const serial = robot?.serialNumber ?? null;
      if (!serial) {
        setSeedError(t('seed.error.noSerial'));
        return;
      }
      const ok = await seedStore.save(serial, pose);
      if (!ok) {
        setSeedError(
          seedStore.error?.startsWith('unregistered:')
            ? t('seed.error.unregistered', { serial })
            : t('seed.error.saveFailed'),
        );
      }
    },
    [robots, seedStore, t],
  );

  const handleSeedPoint = useCallback(
    (x: number, y: number) => {
      if (!seeding) return;
      if (!seeding.anchor) {
        setSeeding({ ...seeding, anchor: { x, y, theta: 0 } });
        return;
      }
      // 둘째 클릭 = 방향. 같은 지점을 다시 누르면 각도가 정의되지 않으므로
      // 0(동쪽)으로 두고 끝낸다 — 제스처가 멈춰 서 있는 것보다 낫다.
      const dx = x - seeding.anchor.x;
      const dy = y - seeding.anchor.y;
      const theta = dx === 0 && dy === 0 ? 0 : Math.atan2(dy, dx);
      const pose: Pose = { x: seeding.anchor.x, y: seeding.anchor.y, theta };
      // 상태 갱신과 부수효과를 **업데이터 밖**에서 한다. setState 의 업데이터는
      // 순수해야 하고 React 는 개발 모드에서 그것을 두 번 호출한다 — 안에서
      // 저장을 부르면 PUT 이 두 번 나가고, 늦은 쪽이 방금 낡은 ETag 로
      // 412 를 받아 "지정했는데 실패했다"가 된다(#113 브라우저 실측).
      setSeeding(null);
      dispatch(seedPoseSet({ robotId: seeding.robotId, pose }));
      void persistSeed(seeding.robotId, pose);
    },
    [seeding, dispatch, persistSeed],
  );

  const handleClearSeed = useCallback(() => {
    if (!selectedRobot) return;
    dispatch(seedPoseCleared({ robotId: selectedRobot.robotId }));
    void persistSeed(selectedRobot.robotId, null);
  }, [dispatch, persistSeed, selectedRobot]);

  const handleSelectRobot = useCallback(
    (robotId: string | null) => dispatch(robotSelected(robotId)),
    [dispatch],
  );
  const handleStatusFilter = useCallback(
    (value: string) => dispatch(statusFilterToggled(value)),
    [dispatch],
  );
  const handleFilter = useCallback(
    (filter: FeedFilter) => dispatch(feedFilterChanged(filter)),
    [dispatch],
  );

  return (
    // gap(useFlexGap) — margin 기반 spacing 은 라이브 띠의 음수 좌우 margin 을 0 으로 덮는다.
    <Stack useFlexGap sx={{ height: '100%', px: 3.5, pb: 2, boxSizing: 'border-box' }} spacing={2}>
      {/* 라이브 셀렉터 바 (ui_spec §3.2.0) + 연결 상태 */}
      {/* useFlexGap: margin 기반 spacing 은 KPI 스트립의 `ml:auto` 를 더 높은
          특이도로 덮는다 — 시안(stripWrap margin-left:auto)의 우측 정렬이
          코드에 있고도 화면에 없던 이유(#133 Master 지적). */}
      {/* 라이브 바 = 콘텐츠 전폭의 흰 띠 + 아래 선(시안 `liveBar`) — 페이지 여백 밖까지 깐다. */}
      <Stack
        direction="row"
        spacing={2}
        alignItems="center"
        useFlexGap
        sx={{ mx: -3.5, px: 3.5, py: 1.25, bgcolor: 'background.paper', borderBottom: 1, borderColor: 'divider', flex: 'none' }}
      >
        {/* 화면 제목은 시안대로 시각적으로 없다(브레드크럼이 말한다) — 낭독기에만 남긴다. */}
        <Typography component="h1" sx={visuallyHidden}>
          {t('title')}
        </Typography>
        <Typography
          sx={{
            fontSize: fs.tableHead,
            fontWeight: 700,
            color: 'probe.textFaint',
            textTransform: 'uppercase',
            letterSpacing: '.05em',
            whiteSpace: 'nowrap',
          }}
        >
          {t('live.barLabel')}
        </Typography>
        {/* 시안 liveDropdown — 검색되는 드롭다운 + 행마다 Live 배지. 고정폭:
            minWidth 만 두면 고른 라이브의 글자 수가 폭을 정해 흔들린다(#133). */}
        <Autocomplete
          options={lives}
          value={live}
          onChange={(_, picked) => setPickedId(picked?.id ?? null)}
          getOptionLabel={(option) => option.name}
          isOptionEqualToValue={(option, value) => option.id === value.id}
          noOptionsText={t('live.noResults')}
          sx={{ width: 200, flex: 'none' }}
          renderOption={({ key, ...optionProps }, option) => (
            <Box
              component="li"
              key={key}
              {...optionProps}
              sx={{ display: 'flex', justifyContent: 'space-between', gap: 1 }}
            >
              <Typography component="span" noWrap sx={{ fontSize: fs.bodyStrong, flex: 1 }}>
                {option.name}
              </Typography>
              <Chip
                label={t('live.badge')}
                color="success"
                variant="outlined"
                sx={{ height: 18, fontSize: fs.badge }}
              />
            </Box>
          )}
          renderInput={(params) => (
            <TextField
              {...params}
              placeholder={t('live.none')}
              slotProps={{
                htmlInput: { ...params.inputProps, 'aria-label': t('live.pick') },
                input: {
                  ...params.InputProps,
                  startAdornment: live ? (
                    <Box
                      sx={{
                        width: 7,
                        height: 7,
                        borderRadius: '50%',
                        bgcolor: 'success.main',
                        ml: 0.75,
                        flex: 'none',
                      }}
                    />
                  ) : undefined,
                },
              }}
            />
          )}
        />
        {/* 로봇 수·sim_time·WS 주소는 하단 상태표시줄이 이미 말한다 — 여기서는
            연결 상태와 되감기 신호만 (#121). 빈 자리는 KPI/알람 스트립(#122). */}
        {live && (
          <>
            {/* 연결 = 점 + 글자(시안) — 채움 칩은 KPI 스트립과 무게가 겹쳤다. 색만으로 말하지 않게 글자가 함께 선다. */}
            <Stack direction="row" spacing={0.75} alignItems="center" data-testid="fleet-connection" sx={{ flex: 'none' }}>
              <Box sx={{ width: 7, height: 7, borderRadius: '50%', bgcolor: CONN_DOT[connectionStatus] }} />
              <Typography variant="body2" color="text.secondary" noWrap>
                {connectionStatus === 'connected'
                  ? t('live.connectedTo', { name: live.name })
                  : t(`connection.${connectionStatus}`, { ns: 'common' })}
              </Typography>
            </Stack>
            <KpiStrip
              kpi={kpi}
              throughput={live ? throughput : null}
              alarms={stripAlarms}
              rewindAt={playClock}
              timeOf={stripTimeOf}
              robotName={stripRobotName}
            />
          </>
        )}
      </Stack>

      {/* 맵 + 운영 현황 패널 */}
      <Stack direction="row" spacing={1.5} sx={{ flex: 1, minHeight: 0 }}>
        <Paper variant="outlined" sx={{ flex: 1, minWidth: 0, overflow: 'hidden', position: 'relative' }}>
          <FleetMap
            solutionId={live?.id ?? null}
            mapId={live?.mapId ?? null}
            mapVersionId={live?.mapVersionId ?? null}
            robots={markers}
            selectedRobotId={selectedRobotId}
            selectedRobot={selectedRobot}
            selectedRobotAlarm={selectedRobotAlarm}
            zoneStates={zoneStates}
            equipmentStates={equipmentStates}
            onSelectRobot={handleSelectRobot}
            seeding={
              seeding ? { label: seeding.label, stage: seeding.anchor ? 'heading' : 'position' } : null
            }
            onSeedPoint={handleSeedPoint}
            onSeedCancel={cancelSeeding}
            onStartSeeding={startSeeding}
            onClearSeed={handleClearSeed}
            seedBusy={seedStore.saving !== null}
            hasSeed={selectedRobot?.seedPose != null}
            showEventMarks={rewind.showEventMarks}
            onToggleEventMarks={() => dispatch(rewindEventMarksToggled())}
          />
          {/* Live Rewind (B11 슬라이스 2) — 바는 상시, 과거 오버레이는 되감기 중만. */}
          {frame && playClock && <RewindModeOverlay clockText={playClock} />}
          {live && (
            <RewindBar
              mode={rewind.mode}
              speed={rewind.speed}
              playheadMs={rewind.playheadMs}
              windowStartMs={rewind.windowStartMs}
              windowEndMs={rewind.windowEndMs}
              liveNowMs={simTimeMs}
              connected={connectionStatus === 'connected'}
              toWall={toWall}
              robotName={(id) => displayRobots.find((r) => r.robotId === id)?.serialNumber ?? null}
              events={frame ? rewind.events : timeline}
              showEventMarks={rewind.showEventMarks}
              loading={rewind.loading}
              onEnter={enterRewind}
              onScrub={(ms) => dispatch(rewindScrubbed(ms))}
              onPlayPause={() =>
                dispatch(rewindModeSet(rewind.mode === 'playing' ? 'paused' : 'playing'))
              }
              onSpeed={(value: RewindSpeed) => dispatch(rewindSpeedSet(value))}
              onExit={() => dispatch(rewindExited())}
              onOpenSettings={() => setRetentionOpen(true)}
            />
          )}
        </Paper>
        <Paper
          variant="outlined"
          sx={{
            // 운영 현황 = 320(시안 `opsPanel`).
            width: opsPanelCollapsed ? 44 : 320,
            flex: 'none',
            overflow: 'hidden',
            transition: 'width .18s ease',
          }}
        >
          <OperationsPanel
            collapsed={opsPanelCollapsed}
            onToggleCollapse={() => dispatch(opsPanelCollapseToggled())}
            filter={feedFilter}
            onFilterChange={handleFilter}
            statusFilter={statusFilter}
            onStatusFilterToggle={handleStatusFilter}
            events={visibleEvents}
            allEvents={displayTimeline}
            robots={visibleRobots}
            allRobots={displayRobots}
            missions={displayMissions}
            orders={displayOrders}
            activeAlarms={displayAlarms}
            nowMs={stripNowMs}
            unreadAlarms={unreadAlarms}
            severityCounts={frame ? null : opsCounts}
            onLoadMore={frame ? undefined : loadMoreOps}
            moreAvailable={!frame && !opsMore.exhausted}
            moreLoading={opsMore.loading}
            selectedRobotId={selectedRobotId}
            onSelectRobot={handleSelectRobot}
            onAcknowledge={() => dispatch(alarmsAcknowledged())}
            onClear={() => dispatch(timelineCleared())}
            onAddOrder={() => setOrderOpen(true)}
            rewindAt={playClock}
            hiddenAhead={hiddenAhead}
            toWall={toWall}
          />
        </Paper>
      </Stack>

      {/* 초기 위치 지정 좌표 입력 폼은 #113(A4-b)에서 제거했다 — 지도가 있는
          화면에서 좌표를 손으로 치게 할 이유가 없고, 로봇도 ID 를 타이핑하는
          대신 지도에서 고른다. 지정은 로봇 팝업 → 지도 클릭 제스처로 옮겼고,
          결과는 `robot_instances.seed_pose` 로 영속된다. */}
      {seedError && (
        <Alert severity="error" onClose={() => setSeedError(null)} sx={{ flexShrink: 0 }}>
          {seedError}
        </Alert>
      )}
      {orderNotice && (
        <Alert
          data-order-notice
          severity="success"
          onClose={() => setOrderNotice(null)}
          sx={{ flexShrink: 0 }}
        >
          {orderNotice}
        </Alert>
      )}
      <OrderDialog
        open={orderOpen}
        onClose={() => setOrderOpen(false)}
        robots={displayRobots}
        solutionId={live?.id ?? null}
        onSubmitted={(notice) => setOrderNotice(notice)}
      />
      <RetentionSettings
        open={retentionOpen}
        onClose={() => setRetentionOpen(false)}
        base={opsBase}
        solutionName={live?.name}
      />
      {rewind.error && (
        <Alert
          severity={rewind.error === 'unavailable' ? 'info' : 'error'}
          onClose={() => dispatch(rewindExited())}
          sx={{ flexShrink: 0 }}
        >
          {t(rewind.error === 'unavailable' ? 'rewind.unavailable' : 'rewind.loadFailed')}
        </Alert>
      )}
    </Stack>
  );
}
