import {
  Box,
  Button,
  Chip,
  Divider,
  IconButton,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  Add as AddIcon,
  CheckCircle as CompletedIcon,
  Cancel as RefusedIcon,
  DeleteOutline as DeleteIcon,
  EditOutlined as EditIcon,
  ErrorOutline as FailedIcon,
  History as OrphanedIcon,
  HourglassEmpty as InFlightIcon,
  Schedule as DeadlineIcon,
  WarningAmber as UnreachableIcon,
  DoDisturbOn as WithdrawIcon,
} from '../../components/icons';
import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import EmptyState from '../../components/EmptyState';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { localClock } from '../fleet/fleetRewind';
import { fs } from '../../theme/tokens';
import {
  useOrderSim,
  useRunControl,
  useWithdraw,
  type OrderSimState,
  type WithdrawError,
} from './useOrderSim';
import ReservationDialog from './ReservationDialog';
import {
  useScenario,
  type SimulationReservation,
  type UpsertReservation,
} from './useScenario';
import {
  countdown,
  editableRowAt,
  inFlight,
  inflowByDestination,
  isWithdrawable,
  nextDueWallMs,
  ordersPerHour,
  rejectionBars,
  resultKey,
  resultTone,
  tallyCells,
  type OrderOutcome,
  type ResultKey,
  type ScheduleView,
  type SimSnapshot,
  type Tally,
  type TallyCellKey,
} from './orderSimTypes';

/** i18n 키는 타입으로 고정돼 있어 템플릿 리터럴을 못 쓴다 — 명시 사상. */
const RECONCILE_LABEL: Record<TallyCellKey, `simulation:reconcile.${TallyCellKey}`> = {
  published: 'simulation:reconcile.published',
  accepted: 'simulation:reconcile.accepted',
  rejected: 'simulation:reconcile.rejected',
  cancelled: 'simulation:reconcile.cancelled',
  completed: 'simulation:reconcile.completed',
  failed: 'simulation:reconcile.failed',
  deadline_exceeded: 'simulation:reconcile.deadline_exceeded',
};

const RESULT_LABEL: Record<ResultKey, `result.${ResultKey}`> = {
  received: 'result.received',
  processing: 'result.processing',
  completed: 'result.completed',
  partially_completed: 'result.partially_completed',
  failed: 'result.failed',
  deadline_exceeded: 'result.deadline_exceeded',
  orphaned: 'result.orphaned',
  rejected: 'result.rejected',
  cancelled: 'result.cancelled',
  refused: 'result.refused',
  unreachable: 'result.unreachable',
};

/**
 * 주문 시뮬레이션 뷰 (TASK-066 ②-a — 시안 `OrderSimulation.dc.html`).
 *
 * 슬라이스 ①이 발행 경로를, ②-a 가 조회 경로를 만들었고 **②-b2 가 제어를
 * 붙였다** — 실행 바의 시작/정지/리셋과 최근 발행의 지목형 취소. 아직 없는 것은
 * **예약 편집**(런타임 편집분을 어디에 둘지가 선결)이다. 값이 없는 자리는 0 이
 * 아니라 **계약 부재**로 말한다(#113 A8).
 */
/**
 * 바깥 프레임 하나 — 기준정보 10장 · 솔루션 1페이지와 같은 기하(Master #189 · 시안
 * `OrderSimulation`): 바깥 여백은 셸(p: 2)이 들고, 테두리 · radius 10 · 안쪽 패딩
 * 16/20/20 의 카드 하나가 실행 막대 · 대조 · 예약 · 최근 발행을 전부 감싼다. 로딩 ·
 * 시뮬레이터 없음도 같은 프레임 안에 선다. 안쪽 카드는 자기 테두리 한 겹 그대로 —
 * 배치 · 값 · 동선은 손대지 않았다.
 */
function Frame({ children }: { children: ReactNode }) {
  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box', overflow: 'auto' }}>
      <Paper
        variant="outlined"
        data-testid="order-simulation-frame"
        sx={{
          minHeight: 640,
          borderRadius: 2.5,
          px: 2.5,
          pt: 2,
          pb: 2.5,
          display: 'flex',
          flexDirection: 'column',
          gap: 2,
          minWidth: 0,
        }}
      >
        {children}
      </Paper>
    </Box>
  );
}

export default function OrderSimulationView() {
  const { t } = useTranslation(['simulation', 'common']);
  const { snapshot, error, loading } = useOrderSim();

  if (loading && !snapshot) {
    return (
      <Frame>
        <Typography color="text.secondary" sx={{ p: 2 }}>
          {t('simulation:loading')}
        </Typography>
      </Frame>
    );
  }
  if (!snapshot) {
    return (
      <Frame>
        <Box sx={{ flex: 1, display: 'flex', p: 2 }}>
          <EmptyState
            variant="panel"
            title={t('simulation:empty.noSimulator.title')}
            description={t('simulation:empty.noSimulator.body')}
          />
        </Box>
      </Frame>
    );
  }

  return (
    <Frame>
      <RunBar snapshot={snapshot} error={error} />
      <Reconciliation snapshot={snapshot} />
      <Stack direction={{ xs: 'column', lg: 'row' }} sx={{ gap: 2, minWidth: 0 }}>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Schedules snapshot={snapshot} />
        </Box>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <RecentPublications snapshot={snapshot} />
        </Box>
      </Stack>
    </Frame>
  );
}

/**
 * 실행 바 — 시뮬레이터 · 경과 · 시뮬 배속 · 연결.
 *
 * **시뮬 배속은 관제의 배속과 다른 것이다**(#123): 관제 `1× 2× 4×` 는 되감기
 * *재생* 배속(순수 클라)이고, 여기 배속은 시뮬 *시계*가 벽시계보다 몇 배 빠른가
 * (서버)다. 그래서 라벨이 "시뮬 배속"이고 값 집합이 같을 이유가 없다.
 */
function RunBar({
  snapshot,
  error,
}: {
  snapshot: SimSnapshot;
  error: OrderSimState['error'];
}) {
  const { t } = useTranslation('simulation');
  const { busy, failed, send } = useRunControl();
  // 켤 시나리오가 없는 상태. 출하 빌드에는 파일 경로가 없으므로(ADR-070 결정 5)
  // `none` = 「아직 어느 솔루션도 이 시뮬레이터를 켜지 않았다」와 같다. 정지 중인
  // 시나리오는 여기 해당하지 않는다 — 그것은 다시 이을 수 있어야 한다.
  const cannotStart = !snapshot.running && snapshot.config_source === 'none';
  const nextMs = nextDueWallMs(snapshot.schedules, snapshot.rate);
  // 만료된 토큰과 죽은 시뮬레이터는 **다른 문제**다 — 하나는 새로고침으로
  // 풀리고 하나는 프로세스를 봐야 한다. 한 문구로 합치면 엉뚱한 데를 뒤진다.
  const connLabel =
    error === 'unauthorized' ? 'conn.unauthorized' : error ? 'conn.stale' : 'conn.live';
  return (
    <Paper variant="outlined" sx={{ px: 2, py: 1.25 }}>
      <Stack direction="row" alignItems="center" sx={{ gap: 2, flexWrap: 'wrap' }}>
        <Chip
          color={error ? 'warning' : 'success'}
          variant={error ? 'outlined' : 'filled'}
          icon={error ? <UnreachableIcon /> : undefined}
          label={t(connLabel)}
        />
        {/* 연결과 **다른 칩**이다 — 숫자가 안 늘 때 시뮬레이터가 죽은 것과 내가
            멈춘 것은 다음 수가 다르다. 한 칩에 합치면 그 둘이 섞인다. */}
        <Chip
          color={snapshot.running ? 'success' : 'warning'}
          variant="outlined"
          label={t(snapshot.running ? 'runBar.running' : 'runBar.stopped')}
        />
        {/* 시뮬레이터 선택 — 오늘 뜨는 것은 하나뿐이다. `ORDER_SIM_URL` 은 상수
            하나이고, 여러 줄이 뜨려면 Solution↔Fleet 라이프사이클이 먼저 선다. */}
        <Field label={t('runBar.simulator')} value={t('runBar.singleInstance')} />
        <Field label={t('runBar.elapsed')} value={countdown(snapshot.elapsed_ms)} />
        <Field label={t('runBar.speed')} value={`${snapshot.rate}×`} />
        <Field
          label={t('runBar.nextDue')}
          value={nextMs === null ? '—' : countdown(nextMs)}
        />
        {/* 시작과 정지를 **동시에 두지 않는다** — 지금 무엇이 가능한지가 곧 지금
            무슨 상태인지다. 배속은 여기 없다: 로봇 시뮬과 **시계를 공유**하므로
            이 화면 전용 다이얼처럼 그리면 거짓말이 된다(브리프 §2.2). */}
        <Stack direction="row" sx={{ gap: 0.5, ml: 'auto' }}>
          {/* 아무도 켜지 않은 시뮬레이터는 여기서 켜지지 않는다 (ADR-070 결정 4) —
              이 막대는 도는 시나리오를 멈추고 잇는 자리이고, 켜는 것은 솔루션 시작이다.
              버튼을 숨기지 않고 **비활성 + 사유**로 두는 것은 규칙 그대로다(D8):
              없는 버튼은 「이 화면엔 그 기능이 없다」로 읽힌다. */}
          <Tooltip title={cannotStart ? t('runBar.notStartedBySolution') : ''}>
            <span>
              <Button
                // 시작 = 주 액션(채움 primary) · 정지 = 보조(회색 외곽선) — 규칙 38 · 39.
                variant={snapshot.running ? 'outlined' : 'contained'}
                color={snapshot.running ? 'inherit' : 'primary'}
                disabled={busy || cannotStart}
                onClick={() => send(snapshot.running ? 'stop' : 'start')}
              >
                {t(snapshot.running ? 'runBar.stop' : 'runBar.start')}
              </Button>
            </span>
          </Tooltip>
          <Button variant="outlined" color="inherit" disabled={busy} onClick={() => send('reset')}>
            {t('runBar.reset')}
          </Button>
        </Stack>
        {failed && (
          <Typography sx={{ fontSize: fs.caption, color: 'error.main' }}>
            {t('runBar.controlFailed')}
          </Typography>
        )}
      </Stack>
    </Paper>
  );
}

function Field({ label, value }: { label: string; value: string }) {
  return (
    <Stack sx={{ minWidth: 0 }}>
      <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{label}</Typography>
      <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
        {value}
      </Typography>
    </Stack>
  );
}

/** 대조 — 시뮬이 보낸 것과 플릿이 아는 것. */
function Reconciliation({ snapshot }: { snapshot: SimSnapshot }) {
  const { t } = useTranslation(['simulation', 'common']);
  const cells = tallyCells(snapshot.tally);
  const unreachable = snapshot.tally.unreachable;
  const orphaned = snapshot.tally.orphaned;
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Stack direction="row" alignItems="baseline" sx={{ gap: 1, mb: 1.5 }}>
        <Typography sx={{ fontWeight: 700 }}>{t('simulation:reconcile.title')}</Typography>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
          {t('simulation:reconcile.hint')}
        </Typography>
      </Stack>
      <Stack direction="row" sx={{ gap: 1, flexWrap: 'wrap' }}>
        {cells.map((cell) => (
          <Paper
            key={cell.key}
            variant="outlined"
            sx={{ px: 2, py: 1.25, flex: '1 1 120px', minWidth: 120 }}
          >
            <Stack direction="row" alignItems="baseline" sx={{ gap: 0.5 }}>
              <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
                {t(RECONCILE_LABEL[cell.key])}
              </Typography>
              {cell.pending && (
                <Typography aria-hidden sx={{ fontSize: fs.caption, color: 'probe.textFaint' }}>
                  *
                </Typography>
              )}
            </Stack>
            <Typography variant="kpi">
              {cell.pending ? '—' : cell.value}
            </Typography>
            {cell.pending && (
              <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                {t('common:pendingContract.value')}
              </Typography>
            )}
          </Paper>
        ))}
      </Stack>
      <RejectionBars tally={snapshot.tally} />
      <Stack sx={{ mt: 1.5, gap: 0.5 }}>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
          {t('simulation:reconcile.inFlight', { count: inFlight(snapshot.tally) })}
        </Typography>
        {/* 도달 실패는 거부와 다른 것이다 — 아무도 판정하지 않았다. 0 이 아닐
            때만 말한다(평시에 늘 떠 있으면 경보가 배경이 된다). */}
        {unreachable > 0 && (
          <Typography sx={{ fontSize: fs.caption, color: 'warning.main' }}>
            {t('simulation:reconcile.unreachable', { count: unreachable })}
          </Typography>
        )}
        {/* 고아는 상설 칸이 아니다 — 청정 실행에서 0 이다가 플릿이 재시작하면
            진행 중 전체만큼 점프한다. 그 점프가 곧 재시작의 증상이라, 늘 떠 있는
            0 칸으로 두면 신호가 배경에 묻힌다(백엔드 `Tally::orphaned`). */}
        {orphaned > 0 && (
          <Typography sx={{ fontSize: fs.caption, color: 'warning.main' }}>
            {t('simulation:reconcile.orphaned', { count: orphaned })}
          </Typography>
        )}
        <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
          {t('common:pendingContract.legend')}
        </Typography>
      </Stack>
    </Paper>
  );
}

/**
 * 사유별 분포 — 거부가 **왜** 났는지(ADR-034).
 *
 * 0 인 사유는 그리지 않는다: 일곱 줄을 늘 세워 두면 여섯 줄이 영원히 비어 있고,
 * 그 벽이 실제로 일어난 한 건을 덮는다. 사유가 하나도 없으면 블록 자체가 없다.
 */
function RejectionBars({ tally }: { tally: Tally }) {
  const { t } = useTranslation('simulation');
  const bars = rejectionBars(tally);
  if (bars.length === 0) return null;
  const max = Math.max(...bars.map(([, count]) => count));

  return (
    <Stack sx={{ mt: 1.5, gap: 0.75 }}>
      <Typography sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary' }}>
        {t('reasons.title')}
      </Typography>
      {bars.map(([reason, count]) => (
        <Stack key={reason} direction="row" alignItems="center" sx={{ gap: 1 }}>
          <Typography sx={{ fontSize: fs.caption, minWidth: 116, color: 'text.secondary' }}>
            {t(`reasons.${reason}`)}
          </Typography>
          {/* 막대는 장식이다 — 숫자가 옆에 있고, 낭독기는 글만 읽는다. */}
          <Box
            aria-hidden
            sx={{
              height: 8,
              borderRadius: 1,
              bgcolor: 'error.light',
              width: `${Math.max(4, (count / max) * 100)}%`,
              maxWidth: 240,
            }}
          />
          <Typography sx={{ fontSize: fs.caption, fontVariantNumeric: 'tabular-nums' }}>
            {count}
          </Typography>
        </Stack>
      ))}
    </Stack>
  );
}

/**
 * 예약 목록 — 이 화면의 주인공(시안 §2.2), ③부터 **편집 표면**(TASK-158).
 *
 * 표는 `/state`(실행 사실 — 다음 발행·누적)를 그리고, 편집 액션은 Solution DB
 * 의 행(id·version)을 **인덱스+이름 매칭**으로 붙인다 — 두 순서가 같다는 것이
 * ADR-043 의 계약이고, push 와 폴링 사이 창에서 어긋난 행은 액션이 빠진다
 * (다음 폴에 돌아온다). 편집은 **결속된 시뮬레이터에서만** — 결속은 시뮬레이션
 * 실행 솔루션의 start 만 만들므로 라이브에서는 이 표면 자체가 서지 않는다(B33).
 */
function Schedules({ snapshot }: { snapshot: SimSnapshot }) {
  const { t } = useTranslation('simulation');
  const scenario = useScenario(snapshot.solution_id);
  const [dialog, setDialog] = useState<{ open: boolean; row: SimulationReservation | null }>({
    open: false,
    row: null,
  });
  const [doomed, setDoomed] = useState<SimulationReservation | null>(null);
  const [saving, setSaving] = useState(false);
  const bound = Boolean(snapshot.solution_id);

  const perHour = ordersPerHour(snapshot.schedules);
  const inflow = inflowByDestination(snapshot.schedules);
  const active = snapshot.schedules.filter((s) => s.next_due_in_ms !== null).length;

  const save = async (body: UpsertReservation) => {
    setSaving(true);
    const ok = dialog.row
      ? await scenario.updateRow(dialog.row, body)
      : await scenario.addRow(body);
    setSaving(false);
    if (ok) setDialog({ open: false, row: null });
  };
  const remove = async () => {
    if (!doomed) return;
    setSaving(true);
    const ok = await scenario.removeRow(doomed);
    setSaving(false);
    if (ok) setDoomed(null);
  };

  const addButton = (
    <span>
      <Button
        variant="outlined" color="inherit"
        startIcon={<AddIcon />}
        disabled={!bound}
        onClick={() => setDialog({ open: true, row: null })}
        data-testid="reservation-add"
      >
        {t('schedules.add')}
      </Button>
    </span>
  );

  return (
    <Paper variant="outlined" sx={{ p: 2, height: '100%' }}>
      <Stack direction="row" alignItems="center" sx={{ mb: 1, gap: 1 }}>
        <Typography sx={{ fontWeight: 700, flex: 1 }}>{t('schedules.title')}</Typography>
        {/* 미결속이면 이유를 이름에 싣는다 — disabled 버튼은 이벤트가 없어 span 이 받는다. */}
        {bound ? addButton : <Tooltip title={t('schedules.addUnbound')}>{addButton}</Tooltip>}
      </Stack>
      {snapshot.schedules.length === 0 ? (
        <EmptyState
          variant="panel"
          title={t('schedules.empty.title')}
          description={t(bound ? 'schedules.empty.boundBody' : 'schedules.empty.body')}
        />
      ) : (
        <>
          <Stack sx={{ gap: 0.25, mb: 1 }}>
            <Typography sx={{ fontSize: fs.body }}>
              {t('schedules.summary', {
                total: snapshot.schedules.length,
                active,
                perHour: Math.round(perHour),
              })}
            </Typography>
            {/* 목적지가 겹치는 것이 정상이다 — 합류 지점의 부하는 예약 줄마다
                흩어져 있어 여기서 합치지 않으면 보이지 않는다(시안 §2.2). */}
            <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
              {inflow
                .map(([dest, rate]) => `${dest} ${Math.round(rate)}/h`)
                .join(' · ')}
            </Typography>
          </Stack>
          <Divider />
          <Table>
            <TableHead>
              <TableRow>
                <TableCell>{t('schedules.col.name')}</TableCell>
                <TableCell>{t('schedules.col.route')}</TableCell>
                <TableCell align="right">{t('schedules.col.period')}</TableCell>
                <TableCell align="right">{t('schedules.col.next')}</TableCell>
                <TableCell align="right">{t('schedules.col.published')}</TableCell>
                {bound && <TableCell align="right" sx={{ width: 76 }} />}
              </TableRow>
            </TableHead>
            <TableBody>
              {snapshot.schedules.map((s, i) => (
                <ScheduleRow
                  key={s.name}
                  schedule={s}
                  rate={snapshot.rate}
                  editable={bound ? editableRowAt(s, scenario.rows, i) : null}
                  showActions={bound}
                  onEdit={(row) => setDialog({ open: true, row })}
                  onDelete={setDoomed}
                />
              ))}
            </TableBody>
          </Table>
        </>
      )}
      {scenario.error && !dialog.open && (
        <Typography sx={{ mt: 1, fontSize: fs.caption, color: 'error.main' }}>
          {scenario.error}
        </Typography>
      )}
      <ReservationDialog
        open={dialog.open}
        row={dialog.row}
        saving={saving}
        error={dialog.open ? scenario.error : null}
        onSave={(body) => void save(body)}
        onClose={() => setDialog({ open: false, row: null })}
      />
      <ConfirmDeleteDialog
        open={doomed !== null}
        targetName={doomed?.name ?? ''}
        deleting={saving}
        onConfirm={() => void remove()}
        onClose={() => setDoomed(null)}
      />
    </Paper>
  );
}

function ScheduleRow({
  schedule,
  rate,
  editable,
  showActions,
  onEdit,
  onDelete,
}: {
  schedule: ScheduleView;
  rate: number;
  /** 이 실행 행에 붙는 편집 스토어의 행 — 매칭 실패면 액션이 빠진다. */
  editable: SimulationReservation | null;
  showActions: boolean;
  onEdit: (row: SimulationReservation) => void;
  onDelete: (row: SimulationReservation) => void;
}) {
  const { t } = useTranslation('simulation');
  // 다시 발행되지 않는 줄은 흐리게 — 셈에서 빠진 것이 읽혀야 한다.
  const nextDueMs = schedule.next_due_in_ms;
  const dormant = nextDueMs === null;
  return (
    <TableRow sx={dormant ? { opacity: 0.55 } : undefined}>
      <TableCell>
        <Stack direction="row" alignItems="center" sx={{ gap: 1 }}>
          <Typography sx={{ fontSize: fs.body }}>{schedule.name}</Typography>
          {schedule.paused && <Chip label={t('schedules.paused')} />}
        </Stack>
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {schedule.payload_type}
        </Typography>
      </TableCell>
      <TableCell sx={{ fontSize: fs.body }}>
        {schedule.origin} → {schedule.destination}
      </TableCell>
      <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
        {schedule.jitter_secs > 0
          ? `${schedule.period_secs}s ±${schedule.jitter_secs}`
          : `${schedule.period_secs}s`}
      </TableCell>
      <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
        {nextDueMs === null ? '—' : countdown(nextDueMs / rate)}
      </TableCell>
      <TableCell align="right" sx={{ fontSize: fs.body, fontVariantNumeric: 'tabular-nums' }}>
        {schedule.limit === null
          ? schedule.published
          : `${schedule.published}/${schedule.limit}`}
      </TableCell>
      {showActions && (
        <TableCell align="right" sx={{ py: 0.5, px: 1, whiteSpace: 'nowrap' }}>
          {/* 행 액션 = 기준정보 목록과 같은 28px 테두리 아이콘(icon-map §15 · 뜻은 툴팁 글자). */}
          {editable && (
            <Stack direction="row" spacing={0.5} sx={{ justifyContent: 'flex-end' }}>
              <RowIconButton title={t('schedules.edit', { name: schedule.name })} onClick={() => onEdit(editable)}>
                <EditIcon />
              </RowIconButton>
              <RowIconButton
                title={t('schedules.delete', { name: schedule.name })}
                color="error"
                onClick={() => onDelete(editable)}
              >
                <DeleteIcon />
              </RowIconButton>
            </Stack>
          )}
        </TableCell>
      )}
    </TableRow>
  );
}

/** 최근 발행 — 대조의 착지점(시안 §2.3) + 지목형 취소(시안 §2.4.1). */
function RecentPublications({ snapshot }: { snapshot: SimSnapshot }) {
  const { t } = useTranslation('simulation');
  const { pending, failed, withdraw } = useWithdraw();
  return (
    <Paper variant="outlined" sx={{ p: 2, height: '100%' }}>
      <Stack direction="row" alignItems="baseline" sx={{ gap: 1, mb: 1 }}>
        <Typography sx={{ fontWeight: 700 }}>{t('recent.title')}</Typography>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
          {t('recent.count', { count: snapshot.recent.length })}
        </Typography>
      </Stack>
      {snapshot.recent.length === 0 ? (
        <EmptyState variant="panel" title={t('recent.empty')} />
      ) : (
        /* 액션 열이 붙어 여섯 칸이 됐고 반폭 패널에는 안 들어간다. 사유를
           툴팁으로 숨기면 대조에서 내려온 사람이 왜인지 못 보므로, 표에 제 폭을
           주고 패널이 가로로 밀리게 둔다. */
        <Box sx={{ maxHeight: 420, overflowY: 'auto', overflowX: 'auto' }}>
          <Table stickyHeader sx={{ minWidth: 560 }}>
            <TableHead sx={{ '& th': { whiteSpace: 'nowrap' } }}>
              <TableRow>
                <TableCell>{t('recent.col.time')}</TableCell>
                <TableCell>{t('recent.col.order')}</TableCell>
                <TableCell>{t('recent.col.schedule')}</TableCell>
                <TableCell>{t('recent.col.route')}</TableCell>
                <TableCell>{t('recent.col.result')}</TableCell>
                <TableCell align="right" sx={{ width: 48 }}>
                  {t('recent.col.action')}
                </TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {snapshot.recent.map((p) => (
                <TableRow key={p.external_id}>
                  <TableCell sx={{ fontSize: fs.caption, fontVariantNumeric: 'tabular-nums' }}>
                    {localClock(p.wall_time_ms)}
                  </TableCell>
                  <TableCell sx={{ fontSize: fs.caption }}>{p.external_id}</TableCell>
                  <TableCell sx={{ fontSize: fs.caption }}>{p.schedule}</TableCell>
                  <TableCell sx={{ fontSize: fs.caption }}>
                    {p.origin} → {p.destination}
                  </TableCell>
                  <TableCell>
                    <Result outcome={p.outcome} />
                  </TableCell>
                  <TableCell align="right" sx={{ p: 0.25 }}>
                    <WithdrawAction
                      externalId={p.external_id}
                      outcome={p.outcome}
                      pending={pending[p.external_id] === true}
                      failed={failed[p.external_id]}
                      onWithdraw={withdraw}
                    />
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
 * 지목형 취소 버튼 — 확률 다이얼이 못 하는 절반(브리프 §2.4.1).
 *
 * 확률 취소는 **배경 소음**이라 언제 터질지 모르고 재현되지 않는다. *"플릿이
 * 진행 중 취소를 제대로 처리하는가"* 는 그 순간 그 주문을 눌러야 볼 수 있다.
 *
 * 끝난 줄에는 **아무것도 그리지 않는다** — 흐린 버튼을 남기면 누를 수 있는
 * 것처럼 보이고, 실패는 사용자 잘못이 아닌데 사용자에게 돌아간다.
 */
function WithdrawAction({
  externalId,
  outcome,
  pending,
  failed,
  onWithdraw,
}: {
  externalId: string;
  outcome: OrderOutcome;
  pending: boolean;
  failed?: WithdrawError;
  onWithdraw: (externalId: string) => void;
}) {
  const { t } = useTranslation('simulation');
  if (!isWithdrawable(outcome)) return null;
  // 사유는 **접근성 이름 안에** 넣는다 — 툴팁은 초점으로도 열리지만 낭독기는
  // 이름을 읽는다. 표가 좁아 글로 적을 자리가 없다고 사유를 잃으면 안 된다.
  const label = failed
    ? `${t('recent.withdraw')} — ${t(`recent.withdrawError.${failed}`)}`
    : t(pending ? 'recent.withdrawing' : 'recent.withdraw');
  return (
    <Tooltip title={label}>
      {/* disabled 버튼은 이벤트를 안 내보내 툴팁이 안 열린다 — span 이 받는다. */}
      <span>
        <IconButton
          color={failed ? 'error' : 'default'}
          disabled={pending}
          onClick={() => onWithdraw(externalId)}
          aria-label={label}
        >
          <WithdrawIcon sx={{ fontSize: 16 }} />
        </IconButton>
      </span>
    </Tooltip>
  );
}

/** 결과 — **색만으로 말하지 않는다**(관제 전역 규칙). 아이콘 + 글을 함께 준다. */
function Result({ outcome }: { outcome: OrderOutcome }) {
  const { t } = useTranslation('simulation');
  const tone = resultTone(outcome);
  const key = resultKey(outcome);
  const state = outcome.kind === 'accepted' ? outcome.state : null;
  // 기한 초과와 고아는 톤이 실패/취소와 겹쳐 아이콘이 없으면 서로 섞인다 —
  // 시계(기한)와 이력(재시작으로 잃음)으로 갈라 색이 아닌 형태로도 읽히게 한다.
  const Icon =
    tone === 'success'
      ? CompletedIcon
      : outcome.kind === 'refused'
        ? RefusedIcon
        : outcome.kind === 'unreachable'
          ? UnreachableIcon
          : state === 'deadline_exceeded'
            ? DeadlineIcon
            : state === 'orphaned'
              ? OrphanedIcon
              : tone === 'error'
                ? FailedIcon
                : InFlightIcon;
  // 사유는 **글로** 행에 붙인다 — 대조표의 "거부 N" 에서 이 줄로 내려왔을 때
  // 왜인지가 보여야 대조가 짚어 준다(툴팁은 마우스 없이는 안 열린다). 취소도
  // 마찬가지다: `진행 중 취소` 는 짐이 로봇 위에 있다는 뜻이라 다음 수가 다르다.
  const rejection =
    outcome.kind !== 'accepted'
      ? undefined
      : outcome.reason
        ? t(`reasons.${outcome.reason}`)
        : outcome.cancel_kind
          ? t(`cancelKind.${outcome.cancel_kind}`)
          : undefined;
  const hint = outcome.kind === 'accepted' ? undefined : outcome.message;
  // 몇 개의 작업으로 갈라졌는지는 상위가 물어볼 수 있게 된 첫 사실이다(B25).
  // 하나짜리는 적지 않는다 — 대부분이 그렇고, 그러면 숫자가 정보가 아니라
  // 배경이 된다. 눈에 띄어야 하는 것은 **한 주문이 여러 구간으로 갈라진 경우**다.
  const legs = outcome.kind === 'accepted' ? (outcome.mission_ids?.length ?? 0) : 0;
  const label = (
    <Stack direction="row" alignItems="center" sx={{ gap: 0.5 }}>
      <Icon sx={{ fontSize: 15, color: `${tone}.main` }} />
      <Typography sx={{ fontSize: fs.caption }}>
        {t(RESULT_LABEL[key])}
        {rejection && ` · ${rejection}`}
        {legs > 1 && ` · ${t('missionCount', { count: legs })}`}
      </Typography>
    </Stack>
  );
  return hint ? <Tooltip title={hint}>{label}</Tooltip> : label;
}
