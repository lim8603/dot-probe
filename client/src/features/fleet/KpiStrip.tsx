import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import { alpha, useTheme, type Theme } from '@mui/material/styles';
import {
  BatteryStd as BatteryIcon,
  Cancel as CriticalIcon,
  History as HistoryIcon,
  Info as InfoIcon,
  NotificationsActive as BellIcon,
  Warning as WarningIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { fs } from '../../theme/tokens';
import { batteryTone, type Severity } from './fleetSlice';
import type { FleetKpi, Ratio, StripAlarm } from './fleetKpi';
import type { TimelineThroughput } from './fleetTypes';

/** 알람이 여럿일 때 다음 건으로 넘어가는 주기(ms) — 시안. */
const ROTATE_MS = 4000;

/** 알람 레인이 실제로 발행되는 유일한 이벤트 (이월 B20). */
const EMITTED_ALARM_KIND = 'TaskFailed';

/** `fleet` 네임스페이스의 `t` — 키가 리터럴로 좁혀져야 오타를 컴파일이 잡는다. */
type FleetT = ReturnType<typeof useTranslation<'fleet'>>['t'];

const SEVERITY_ICON: Record<Severity, ReactNode> = {
  critical: <CriticalIcon sx={{ fontSize: 16 }} />,
  warning: <WarningIcon sx={{ fontSize: 16 }} />,
  info: <InfoIcon sx={{ fontSize: 16 }} />,
};

export interface KpiStripProps {
  kpi: FleetKpi;
  /** 오늘(달력일) 완료 수 — 시간축 KPI(서버 집계). 라이브에서만·되감기 중엔 뺀다. */
  throughput?: TimelineThroughput | null;
  /** 스트립을 점유할 최근 알람(최신순). 비면 KPI 를 띄운다. */
  alarms: StripAlarm[];
  /** 되감기 재생 시각 표기 — null 이면 라이브. */
  rewindAt?: string | null;
  /** sim 시각 → 표시 문자열(로컬시간 우선). */
  timeOf: (simMs: number) => string;
  robotName: (robotId: string) => string | null;
}

/**
 * 관제 헤더 KPI/알람 스트립 (이월 B19 + B11 KPI, 시안 `AppShell` 헤더 스트립).
 *
 * 여기 서는 지표는 **다른 표면이 말하지 않는 것**뿐이다 — 로봇 상태별 절대수는
 * 운영 현황 패널이, 총 로봇 수·연결은 하단 상태바가 이미 말한다(#121 이 헤더를
 * 비운 이유가 그것이다).
 *
 * 알람이 있으면 KPI 를 밀어내고 그 자리를 차지한다: 지표는 상시 참이지만 알람은
 * 지금 봐야 하는 것이다. 창을 벗어나면 스스로 KPI 로 돌아온다.
 */
export default function KpiStrip({
  kpi,
  throughput = null,
  alarms,
  rewindAt = null,
  timeOf,
  robotName,
}: KpiStripProps) {
  const theme = useTheme();
  const { t } = useTranslation('fleet');
  const severity = alarms[0]?.severity ?? null;

  const severityColor =
    severity === 'critical'
      ? theme.palette.error.main
      : severity === 'warning'
        ? theme.palette.probe.fillWarning
        : theme.palette.primary.main;

  const cells = useMemo(() => {
    const base = kpiCells(kpi, theme, t);
    // 처리량은 서버 집계 '오늘' 값이라 되감기 재생 프레임과 축이 다르다 —
    // 되감기 중엔 섞지 않고(과거/오늘 혼선 방지), 라이브에서만 카드를 세운다.
    if (!rewindAt && throughput) {
      base.push(throughputCell(throughput, theme, t));
    }
    return base;
  }, [kpi, throughput, rewindAt, theme, t]);

  return (
    <Stack
      data-kpi-strip
      data-strip-mode={alarms.length === 0 ? 'kpi' : alarms.length === 1 ? 'alarm' : 'alarmMulti'}
      direction="row"
      alignItems="stretch"
      sx={{
        ml: 'auto',
        height: 46,
        maxWidth: '100%',
        borderRadius: '9px',
        overflow: 'hidden',
        boxSizing: 'border-box',
        border: '1px solid',
        ...(severity
          ? {
              // 알람 문구는 길이가 제각각이라 줄어들 수 있어야 한다. KPI 는 칸이
              // 고정폭이므로 줄어들면 숫자가 잘린다.
              width: alarms.length > 1 ? 600 : 520,
              minWidth: 220,
              flex: '0 1 auto',
              borderColor: alpha(severityColor, 0.4),
              bgcolor: alpha(severityColor, 0.06),
              boxShadow: `inset 3px 0 0 ${severityColor}`,
            }
          : { flex: 'none', borderColor: 'divider', bgcolor: 'background.paper' }),
      }}
    >
      {/* 되감기 중이라면 스트립도 그 시점 값이다 — 말하지 않으면 지금으로 읽힌다. */}
      {rewindAt && (
        <Stack
          direction="row"
          alignItems="center"
          spacing={0.6}
          sx={{
            px: 1.4,
            flex: 'none',
            color: 'probe.fillWarning',
            bgcolor: 'rgba(245,124,0,.10)',
            borderRight: '1px dashed rgba(245,124,0,.5)',
            fontSize: fs.badge,
            fontWeight: 700,
            whiteSpace: 'nowrap',
            fontVariantNumeric: 'tabular-nums',
          }}
        >
          <HistoryIcon sx={{ fontSize: 12 }} />
          <span>{t('strip.asOf', { time: rewindAt })}</span>
        </Stack>
      )}

      {alarms.length === 0 ? (
        cells.map((cell, i) => <KpiCell key={cell.key} cell={cell} first={i === 0} />)
      ) : (
        <AlarmOccupancy
          // 새 알람이 오면 순환을 처음부터 — 방금 난 일이 맨 뒤에서 기다리면 안 된다.
          key={alarms[0].key}
          alarms={alarms}
          color={severityColor}
          timeOf={timeOf}
          robotName={robotName}
        />
      )}
    </Stack>
  );
}

interface Cell {
  key: string;
  label: string;
  value: string;
  unit: string;
  sub: string;
  color: string;
  /** 0–100. null 이면 트랙을 그리지 않는다(비율이 아닌 지표). */
  bar: number | null;
  icon?: ReactNode;
}

const pct = (r: Ratio) => Math.round(r.ratio * 100);

function kpiCells(kpi: FleetKpi, theme: Theme, t: FleetT): Cell[] {
  const dash = '—';
  const battery = kpi.lowestBattery === null ? null : Math.round(kpi.lowestBattery.value * 100);
  const batteryColor = theme.palette[batteryTone(battery)].main;

  return [
    {
      key: 'utilization',
      label: t('strip.utilization'),
      value: kpi.utilization ? String(pct(kpi.utilization)) : dash,
      unit: kpi.utilization ? '%' : '',
      // 꺼 둔 로봇이 있으면 분모가 왜 그 수인지 덧붙인다 (ADR-068) — 가동률은
      // 가용 대수 기준이므로, 설명이 없으면 열 대 현장의 「2/8」이 오류로 읽힌다.
      sub: kpi.utilization
        ? kpi.offDuty > 0
          ? `${t('strip.utilizationSub', { ...kpi.utilization })} · ${t('strip.offDuty', {
              count: kpi.offDuty,
            })}`
          : t('strip.utilizationSub', { ...kpi.utilization })
        : t('strip.noFleet'),
      color: theme.palette.primary.main,
      bar: kpi.utilization ? pct(kpi.utilization) : null,
    },
    {
      key: 'battery',
      label: t('strip.lowestBattery'),
      value: battery === null ? dash : String(battery),
      unit: battery === null ? '' : '%',
      sub: kpi.lowestBattery?.label ?? t('strip.noReport'),
      color: battery === null ? theme.palette.text.disabled : batteryColor,
      bar: battery,
      icon: <BatteryIcon sx={{ fontSize: 13 }} />,
    },
    {
      key: 'stalled',
      label: t('strip.stalled'),
      value: String(kpi.stalled),
      unit: t('strip.unitRobots'),
      // 스톨 "후보"다 — 제자리 작업(리프트·도킹)도 여기 걸린다.
      sub: kpi.stalled > 0 ? t('strip.stalledSub') : t('strip.noStall'),
      color: kpi.stalled > 0 ? theme.palette.warning.dark : theme.palette.text.disabled,
      bar: null,
      icon: kpi.stalled > 0 ? <WarningIcon sx={{ fontSize: 13 }} /> : undefined,
    },
    {
      key: 'mission',
      label: t('strip.missionProgress'),
      value: kpi.missionProgress ? String(pct(kpi.missionProgress)) : dash,
      unit: kpi.missionProgress ? '%' : '',
      sub: kpi.missionProgress
        ? t('strip.missionProgressSub', { ...kpi.missionProgress })
        : t('strip.noMission'),
      color: theme.palette.secondary.main,
      bar: kpi.missionProgress ? pct(kpi.missionProgress) : null,
    },
  ];
}

/**
 * 오늘 완료 수 카드 — 서버가 달력일 창으로 집계한 시간축 KPI(라이브 전용). 주
 * 숫자 = 완료 주문, 부제 = 완료 임무·태스크. 비율이 아니라 트랙(bar)은 없다.
 */
function throughputCell(tp: TimelineThroughput, theme: Theme, t: FleetT): Cell {
  return {
    key: 'throughput',
    label: t('strip.throughput'),
    value: String(tp.completed_orders),
    unit: t('strip.unitOrders'),
    sub: t('strip.throughputSub', {
      missions: tp.completed_missions,
      tasks: tp.completed_tasks,
    }),
    color: theme.palette.success.main,
    bar: null,
  };
}

function KpiCell({ cell, first }: { cell: Cell; first: boolean }) {
  return (
    <Stack
      data-kpi={cell.key}
      justifyContent="center"
      sx={{
        gap: 0.5,
        px: 1.9,
        flex: 'none',
        whiteSpace: 'nowrap',
        borderLeft: first ? undefined : '1px solid',
        borderColor: 'divider',
      }}
    >
      <Typography sx={{ fontSize: fs.micro, fontWeight: 700, letterSpacing: '.02em', color: 'probe.textFaint' }}>
        {cell.label}
      </Typography>
      <Stack direction="row" alignItems="baseline" spacing={0.5}>
        {cell.icon && (
          <Box sx={{ display: 'flex', alignSelf: 'center', color: cell.color }}>{cell.icon}</Box>
        )}
        <Typography
          sx={{
            fontSize: fs.kpi,
            fontWeight: 700,
            lineHeight: 1,
            color: cell.color,
            fontVariantNumeric: 'tabular-nums',
          }}
        >
          {cell.value}
        </Typography>
        <Typography sx={{ fontSize: fs.badge, fontWeight: 700, color: cell.color, opacity: 0.75 }}>
          {cell.unit}
        </Typography>
        <Typography sx={{ fontSize: fs.micro, color: 'text.secondary', ml: 0.4 }}>{cell.sub}</Typography>
      </Stack>
      {cell.bar !== null && (
        <Box sx={{ height: 3, borderRadius: '2px', bgcolor: 'action.hover' }}>
          <Box
            sx={{
              height: '100%',
              borderRadius: '2px',
              width: `${Math.max(2, Math.min(100, cell.bar))}%`,
              bgcolor: cell.color,
            }}
          />
        </Box>
      )}
    </Stack>
  );
}

/**
 * 알람 점유 — 여럿이면 {@link ROTATE_MS} 마다 다음 건으로 넘어간다.
 *
 * 순환 위치를 부모가 아니라 여기서 들고 있는 이유: 부모는 새 알람이 올 때
 * `key` 로 이 컴포넌트를 갈아 끼운다. 그러면 위치가 자연히 0 으로 돌아가므로
 * effect 안에서 상태를 되돌릴 일이 없다.
 */
function AlarmOccupancy({
  alarms,
  color,
  timeOf,
  robotName,
}: {
  alarms: StripAlarm[];
  color: string;
  timeOf: (simMs: number) => string;
  robotName: (robotId: string) => string | null;
}) {
  const { t } = useTranslation('fleet');
  const [cursor, setCursor] = useState(0);

  useEffect(() => {
    if (alarms.length < 2) return undefined;
    const timer = setInterval(() => setCursor((c) => c + 1), ROTATE_MS);
    return () => clearInterval(timer);
  }, [alarms.length]);

  const current = alarms[cursor % alarms.length];
  const who = current.robotId ? (robotName(current.robotId) ?? current.robotId.slice(0, 8)) : null;
  // 발행자가 있는 종류는 하나뿐이다(B20) — 나머지가 뜨면 계약 부재를 함께 말한다.
  const pending = current.kind !== EMITTED_ALARM_KIND;

  return (
    <>
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.75}
        sx={{
          pl: 1.6,
          pr: 1.5,
          flex: 'none',
          color,
          borderRight: '1px solid',
          borderColor: alpha(color, 0.3),
          fontSize: fs.badge,
          fontWeight: 700,
          whiteSpace: 'nowrap',
        }}
      >
        <BellIcon sx={{ fontSize: 13 }} />
        {/* "최근"이 문구에 있다 — 활성 알람 상태는 계약에 없다(B20). */}
        <span>{t('strip.recentAlarm')}</span>
      </Stack>

      <Stack
        data-strip-alarm={current.key}
        direction="row"
        alignItems="center"
        spacing={1.1}
        sx={{ flex: 1, minWidth: 0, px: 1.75 }}
      >
        <Box sx={{ display: 'flex', color, flex: 'none' }}>{SEVERITY_ICON[current.severity]}</Box>
        <Box
          sx={{
            display: 'inline-flex',
            alignItems: 'center',
            height: 19,
            px: 1,
            borderRadius: '5px',
            flex: 'none',
            color,
            bgcolor: alpha(color, 0.12),
            fontSize: fs.badge,
            fontWeight: 800,
          }}
        >
          {t(`severity.${current.severity}`)}
        </Box>
        <Typography
          sx={{ fontSize: fs.help, fontWeight: 700, color: 'text.secondary', flex: 'none', fontVariantNumeric: 'tabular-nums' }}
        >
          {timeOf(current.simTimeMs)}
        </Typography>
        {who && (
          <Typography sx={{ fontSize: fs.label, fontWeight: 700, flex: 'none' }}>{who}</Typography>
        )}
        <Typography noWrap sx={{ fontSize: fs.caption, color: 'text.secondary', minWidth: 0 }}>
          {current.detail ?? t(`event.${current.kind}`, { defaultValue: current.kind })}
        </Typography>
        {pending && (
          <Typography
            sx={{
              fontSize: fs.micro,
              fontWeight: 700,
              color: 'probe.textFaint',
              border: '1px dashed',
              borderColor: 'divider',
              borderRadius: '4px',
              px: 0.6,
              flex: 'none',
              whiteSpace: 'nowrap',
            }}
          >
            {t('strip.pendingEmitter')}
          </Typography>
        )}
      </Stack>

      {alarms.length > 1 && (
        <Stack
          alignItems="flex-end"
          justifyContent="center"
          sx={{ gap: 0.5, px: 1.5, flex: 'none', borderLeft: '1px solid', borderColor: 'divider' }}
        >
          <Stack direction="row" alignItems="center" spacing={0.5}>
            {alarms.map((alarm, i) => (
              <Box
                key={alarm.key}
                sx={{
                  width: 5,
                  height: 5,
                  borderRadius: '50%',
                  bgcolor: i === cursor % alarms.length ? color : 'action.disabled',
                }}
              />
            ))}
          </Stack>
          <Typography sx={{ fontSize: fs.micro, fontWeight: 700, color: 'probe.textFaint', whiteSpace: 'nowrap' }}>
            {t('strip.rotating', { n: alarms.length })}
          </Typography>
        </Stack>
      )}
    </>
  );
}
