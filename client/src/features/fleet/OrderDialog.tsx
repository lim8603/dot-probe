import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  IconButton,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import {
  Add as AddIcon,
  Cancel as CloseSmIcon,
  Close as CloseIcon,
  Warning as WarnIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { apiClient, buildPageQuery, currentAuthToken } from '../../api/client';
import type { Paged, components } from '../../api/types';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import type { Robot } from './fleetTypes';
import { STATUS_TONE, modeIsTrustworthy, modeMark } from './robotStatus';
import { submitOrder, submitSwUpdateOrder } from './orderApi';

type SwRelease = components['schemas']['SwRelease'];
type Payload = components['schemas']['Payload'];
type JobTemplate = components['schemas']['JobTemplate'];

/** 한 계열과 그 계열이 가진 버전들 — `/sw-releases` 한 번을 계열별로 묶은 것. */
interface ReleaseLine {
  /** 계열 id(`package_id`). */
  id: string;
  /** 계열 이름(모델). */
  name: string;
  /** 등록 최신순 버전 — 각 항목이 서버로 보낼 `release_id` 를 든다. */
  versions: { version: string; releaseId: string }[];
}

/** 지점 드롭다운 한 항목 — 존·설비를 한 목록에 섞고 어휘로 구분한다(시안 §1). */
interface LocationOption {
  /** 서버로 보낼 값(오버레이 존/설비 id). */
  id: string;
  /** 표시 어휘 = `종류 · ID 이름`. */
  label: string;
}

/** 주문 종류 탭 — 표시 순서는 운반·이동·작업·SW(시안: SW 가 가장 특수해 맨 뒤). */
const ORDER_KINDS = ['carry', 'move', 'job', 'sw'] as const;
type OrderKind = (typeof ORDER_KINDS)[number];

/** 라벨 옆 `* 계약 준비 중` 점선 태그 — 원천 계약이 아직 없는 칸을 표시한다(시안 §6). */
function ProvisionalTag({ text }: { text: string }) {
  return (
    <Box
      component="span"
      sx={{
        ml: 0.625,
        px: 0.625,
        height: 15,
        lineHeight: '15px',
        borderRadius: '4px',
        fontSize: 9.5,
        fontWeight: 600,
        color: 'text.disabled',
        border: '1px dashed',
        borderColor: 'divider',
        whiteSpace: 'nowrap',
      }}
    >
      * {text}
    </Box>
  );
}

/** 폼 칸 라벨 — 굵은 소제목 + 선택적 `* 계약 준비 중` 태그. */
function FieldLabel({ text, provisional }: { text: string; provisional?: string }) {
  return (
    <Stack direction="row" alignItems="center">
      <Typography sx={{ fontSize: 12.5, fontWeight: 700, color: 'text.secondary' }}>{text}</Typography>
      {provisional && <ProvisionalTag text={provisional} />}
    </Stack>
  );
}

/** 지점 셀렉트 — 존·설비 혼합 목록에서 한 곳을 고른다(이동 목적지 · 운반 출발/도착 공용). */
function LocationSelect({
  value,
  onChange,
  options,
  placeholder,
  emptyHint,
  dataAttr,
}: {
  value: string;
  onChange: (id: string) => void;
  options: LocationOption[];
  placeholder: string;
  emptyHint: string;
  dataAttr: string;
}) {
  const empty = options.length === 0;
  return (
    <TextField
      select
      size="small"
      fullWidth
      value={value}
      helperText={empty ? emptyHint : undefined}
      onChange={(e) => onChange(e.target.value)}
      slotProps={{ select: { displayEmpty: true }, htmlInput: { [dataAttr]: true } }}
    >
      <MenuItem value="">
        <Typography component="span" sx={{ color: 'text.disabled', fontSize: 13 }}>
          {placeholder}
        </Typography>
      </MenuItem>
      {options.map((o) => (
        <MenuItem key={o.id} value={o.id}>
          {o.label}
        </MenuItem>
      ))}
    </TextField>
  );
}

export interface OrderDialogProps {
  open: boolean;
  onClose: () => void;
  /** 대상 선택에 쓰는 라이브 로스터 — 로스터와 같은 어휘(시리얼·모드·상태)로 고른다. */
  robots: Robot[];
  /** 라이브 솔루션 id — 지점 목록(존·설비)을 그 솔루션의 오버레이에서 읽는다. */
  solutionId: string | null;
  /** 제출 성공 시 부모가 운영 현황에 띄울 한 줄. */
  onSubmitted: (notice: string) => void;
}

/**
 * 관제 [+ 주문 추가] 다이얼로그 (TASK-064 ④-d SW · TASK-060 Q2 운반·이동 · 작업양식).
 *
 * 네 탭이 한 다이얼로그 안에 있고(시안 §3), 탭을 바꿔도 채운 값은 살아 있다.
 * **작업양식** 탭은 양식을 고르고 그 자리(`{…}`)를 채워 제출한다 — 자리 목록은
 * 서버가 스켈레톤에서 파생해 실어 오므로(콘솔은 파싱하지 않는다) 고른 양식만큼
 * 입력 칸이 선다. 거부는 제출 시 서버가 판정해 제자리에 돌려주고(시안 §공통 규칙),
 * 화면이 이미 아는 누락(빈 자리 등)은 왕복 없이 먼저 잡는다.
 */
export default function OrderDialog({ open, onClose, robots, solutionId, onSubmitted }: OrderDialogProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();

  const [kind, setKind] = useState<OrderKind>('sw');
  // SW 탭
  const [lineId, setLineId] = useState('');
  const [releaseId, setReleaseId] = useState('');
  const [targets, setTargets] = useState<string[]>([]);
  const [serial, setSerial] = useState('');
  // 이동 탭
  const [moveDest, setMoveDest] = useState('');
  const [moveRobot, setMoveRobot] = useState(''); // '' = 지목 없음(관제가 배차)
  // 운반 탭
  const [carryOrigin, setCarryOrigin] = useState('');
  const [carryDest, setCarryDest] = useState('');
  const [carryPayload, setCarryPayload] = useState('');
  // 작업 탭
  const [jobTemplateId, setJobTemplateId] = useState('');
  const [jobBindings, setJobBindings] = useState<Record<string, string>>({});
  // 공용
  const [rejects, setRejects] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);

  const [lines, setLines] = useState<ReleaseLine[]>([]);
  const [loadError, setLoadError] = useState(false);
  const [payloads, setPayloads] = useState<Payload[]>([]);
  const [jobTemplates, setJobTemplates] = useState<JobTemplate[]>([]);

  // 지점 목록은 라이브 솔루션의 오버레이(지금 맵이 그리는 존·설비)에서 온다. 전용
  // 「지점 카탈로그」계약은 아직 없어 `* 계약 준비 중`(시안 §1) — 원천이 서면 목록만
  // 바뀌고 폼은 그대로다. 다이얼로그가 닫혀 있으면 읽지 않는다(맵이 이미 읽는 것과 중복 방지).
  const overlay = useOverlayDocument(open && solutionId ? solutionId : undefined);
  const locations = useMemo<LocationOption[]>(() => {
    const zones = overlay.doc.zones.map((z) => ({
      id: z.id,
      label: `${t('order.loc.zone')} · ${z.id} ${z.name}`,
    }));
    const equips = overlay.doc.equipments.map((e) => ({
      id: e.id,
      label: `${t('order.loc.equipment')} · ${e.id} ${e.label ?? e.equipment_type}`,
    }));
    return [...zones, ...equips];
  }, [overlay.doc, t]);
  const locLabel = useCallback(
    (id: string) => locations.find((l) => l.id === id)?.label ?? id,
    [locations],
  );

  // 대상 후보 = 시리얼을 아는 로봇만(서버는 시리얼로 조인한다). 로스터 순서 유지.
  const roster = useMemo(
    () => robots.filter((r): r is Robot & { serialNumber: string } => r.serialNumber !== null),
    [robots],
  );
  const fleetSerials = useMemo(() => new Set(roster.map((r) => r.serialNumber)), [roster]);

  const reset = useCallback(() => {
    setKind('sw');
    setLineId('');
    setReleaseId('');
    setTargets([]);
    setSerial('');
    setMoveDest('');
    setMoveRobot('');
    setCarryOrigin('');
    setCarryDest('');
    setCarryPayload('');
    setJobTemplateId('');
    setJobBindings({});
    setRejects([]);
  }, []);

  // 열릴 때 릴리즈 카탈로그와 운반물 목록을 한 번씩 읽는다. `/sw-releases` 한 행이
  // 계열(package)·버전·release_id 를 다 실어, 계열 목록도 여기서 나온다. 운반물은
  // 기준정보 `/payloads`(시안 배경 — 운반물은 기준정보 목록이 있다).
  useEffect(() => {
    if (!open) return;
    reset();
    setLoadError(false);
    let alive = true;
    apiClient
      .get<Paged<SwRelease>>(
        `/sw-releases${buildPageQuery({ page: 0, pageSize: 200, sort: 'created_at:desc', filters: {} })}`,
      )
      .then((page) => {
        if (!alive) return;
        const byPackage = new Map<string, ReleaseLine>();
        for (const rel of page.items) {
          const line = byPackage.get(rel.package_id) ?? {
            id: rel.package_id,
            name: rel.package_name,
            versions: [],
          };
          line.versions.push({ version: rel.version, releaseId: rel.id });
          byPackage.set(rel.package_id, line);
        }
        setLines([...byPackage.values()]);
      })
      .catch(() => {
        if (alive) setLoadError(true);
      });
    apiClient
      .get<Paged<Payload>>(
        `/payloads${buildPageQuery({ page: 0, pageSize: 200, sort: 'name:asc', filters: {} })}`,
      )
      .then((page) => {
        if (alive) setPayloads(page.items);
      })
      .catch(() => {
        if (alive) setPayloads([]);
      });
    // 작업양식 기준정보 — 각 행이 자리(`placeholders`)를 파생해 실어 온다(서버 소유
    // 추출, 콘솔은 파싱하지 않는다). 고른 양식의 자리만큼 입력 칸을 세운다.
    apiClient
      .get<Paged<JobTemplate>>(
        `/job-templates${buildPageQuery({ page: 0, pageSize: 200, sort: 'name:asc', filters: {} })}`,
      )
      .then((page) => {
        if (alive) setJobTemplates(page.items);
      })
      .catch(() => {
        if (alive) setJobTemplates([]);
      });
    return () => {
      alive = false;
    };
  }, [open, reset]);

  const currentLine = useMemo(() => lines.find((l) => l.id === lineId) ?? null, [lines, lineId]);

  const currentJobTemplate = useMemo(
    () => jobTemplates.find((jt) => jt.id === jobTemplateId) ?? null,
    [jobTemplates, jobTemplateId],
  );
  // 고른 양식의 자리(서버가 파생) — 없으면 채울 것 없이 그대로 제출된다.
  const jobPlaceholders = useMemo(
    () => currentJobTemplate?.placeholders ?? [],
    [currentJobTemplate],
  );

  const toggleTarget = useCallback((id: string) => {
    setRejects([]);
    setTargets((cur) => (cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id]));
  }, []);

  const addSerial = useCallback(() => {
    const raw = serial.trim().toUpperCase();
    if (!raw) return;
    setSerial('');
    setRejects([]);
    setTargets((cur) => (cur.includes(raw) ? cur : [...cur, raw]));
  }, [serial]);

  // 직접 입력으로 들어온, 로스터에 없는 시리얼 — 칩으로 서고 X 로 뺀다.
  const extraChips = useMemo(
    () => targets.filter((id) => !fleetSerials.has(id)),
    [targets, fleetSerials],
  );

  // 운반 출발=도착은 제출 전에 인라인으로 잡는다(서버까지 보내지 않는다, 시안 운반 탭).
  const carrySameLocation = carryOrigin !== '' && carryOrigin === carryDest;

  const rejectionMessage = (reason: string | undefined): string => {
    switch (reason) {
      case 'NoServicePoint':
        return t('order.reject.noServicePoint');
      case 'UnknownRobot':
        return t('order.reject.unknownRobotServer');
      default:
        return t('order.reject.refused', { reason: reason ?? '' });
    }
  };

  const submit = useCallback(async () => {
    const local: string[] = [];

    // 종류별 화면-측 검증 + 전선 body 조립.
    let body: Parameters<typeof submitOrder>[0] | null = null;
    let sw: { line: ReleaseLine; version: string } | null = null;

    if (kind === 'sw') {
      const line = currentLine;
      if (!line || !releaseId) local.push(t('order.reject.releaseRequired'));
      if (targets.length === 0) local.push(t('order.reject.targetRequired'));
      // 함대에 없는 시리얼은 화면이 안다 — 로봇별로 먼저 잡는다(직접 입력의 오타 자리).
      for (const id of targets) {
        if (!fleetSerials.has(id)) local.push(t('order.reject.unknownRobot', { serial: id }));
      }
      if (local.length === 0 && line) {
        sw = { line, version: line.versions.find((v) => v.releaseId === releaseId)?.version ?? '' };
      }
    } else if (kind === 'move') {
      if (!moveDest) local.push(t('order.reject.destRequired'));
      if (local.length === 0) {
        body = { kind: 'move', destination: moveDest, robot: moveRobot || undefined };
      }
    } else if (kind === 'carry') {
      if (!carryOrigin) local.push(t('order.reject.originRequired'));
      if (!carryDest) local.push(t('order.reject.destRequired'));
      if (!carryPayload) local.push(t('order.reject.payloadRequired'));
      if (carrySameLocation) local.push(t('order.reject.sameLocation'));
      if (local.length === 0) {
        body = { kind: 'transport', origin: carryOrigin, destination: carryDest, payload_type: carryPayload };
      }
    } else if (kind === 'job') {
      if (!jobTemplateId) local.push(t('order.reject.templateRequired'));
      // 자리마다 값이 있어야 한다 — 빈 자리는 Fleet 이 Unbound 로 거부하므로 먼저 잡는다.
      for (const name of jobPlaceholders) {
        if (!(jobBindings[name] ?? '').trim()) local.push(t('order.reject.bindingRequired', { name }));
      }
      if (local.length === 0) {
        const filled: Record<string, string> = {};
        for (const name of jobPlaceholders) filled[name] = jobBindings[name].trim();
        body = { kind: 'job_template', template_id: jobTemplateId, bindings: filled };
      }
    }

    if (local.length > 0) {
      setRejects(local);
      return;
    }

    const token = currentAuthToken();
    if (!token) {
      setRejects([t('order.reject.noSession')]);
      return;
    }

    setSubmitting(true);
    try {
      const receipt = sw
        ? await submitSwUpdateOrder({ releaseId, robots: targets }, token)
        : await submitOrder(body!, token);
      if (receipt.accepted) {
        if (sw) {
          onSubmitted(
            t('order.notice.sw', {
              line: sw.line.name,
              version: sw.version,
              count: receipt.missionCount ?? targets.length,
            }),
          );
        } else if (kind === 'move') {
          onSubmitted(t('order.notice.move', { dest: locLabel(moveDest) }));
        } else if (kind === 'job') {
          onSubmitted(t('order.notice.job', { template: currentJobTemplate?.name ?? '' }));
        } else {
          onSubmitted(
            t('order.notice.carry', { origin: locLabel(carryOrigin), dest: locLabel(carryDest) }),
          );
        }
        onClose();
      } else {
        setRejects([rejectionMessage(receipt.rejection)]);
      }
    } catch (e) {
      setRejects([t('order.reject.network', { detail: e instanceof Error ? e.message : '' })]);
    } finally {
      setSubmitting(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    kind,
    currentLine,
    releaseId,
    targets,
    fleetSerials,
    moveDest,
    moveRobot,
    carryOrigin,
    carryDest,
    carryPayload,
    carrySameLocation,
    jobTemplateId,
    jobPlaceholders,
    jobBindings,
    currentJobTemplate,
    locLabel,
    onClose,
    onSubmitted,
    t,
  ]);

  // 거부 박스 — 제출 시 판정이 여기로 돌아온다(SW·운반·이동 공용).
  const rejectsBox = rejects.length > 0 && (
    <Stack
      data-order-rejects
      spacing={0.75}
      sx={{
        p: '10px 12px',
        borderRadius: 2,
        bgcolor: alpha(theme.palette.error.main, 0.1),
        border: '1px solid',
        borderColor: alpha(theme.palette.error.main, 0.32),
      }}
    >
      {rejects.map((msg, i) => (
        <Stack key={i} direction="row" alignItems="flex-start" spacing={0.875}>
          <WarnIcon sx={{ fontSize: 14, color: 'error.main', mt: '1px', flex: 'none' }} />
          <Typography sx={{ fontSize: 12, lineHeight: 1.5, color: 'error.main' }}>{msg}</Typography>
        </Stack>
      ))}
    </Stack>
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth="xs"
      fullWidth
      slotProps={{ paper: { sx: { borderRadius: 2.75, width: 520, maxWidth: '100%' } } }}
    >
      {/* 헤드 */}
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        sx={{ px: 2.25, pt: 2, pb: 1.25 }}
      >
        <Typography sx={{ fontSize: 15.5, fontWeight: 700 }}>{t('order.title')}</Typography>
        <IconButton
          size="small"
          onClick={onClose}
          aria-label={t('order.cancel')}
          sx={{ width: 26, height: 26, borderRadius: '7px', border: '1px solid', borderColor: 'divider' }}
        >
          <CloseIcon sx={{ fontSize: 15 }} />
        </IconButton>
      </Stack>

      {/* 종류 탭 — 운반·이동·작업·SW. 탭을 바꿔도 채운 값은 살아 있다(시안 §3) */}
      <Stack
        direction="row"
        spacing={0.75}
        sx={{ px: 2.25, pb: 1.5, borderBottom: '1px solid', borderColor: 'divider' }}
      >
        {ORDER_KINDS.map((k) => {
          const on = k === kind;
          return (
            <Box
              key={k}
              role="tab"
              aria-selected={on}
              data-order-kind={k}
              onClick={() => {
                setKind(k);
                setRejects([]);
              }}
              sx={{
                display: 'flex',
                alignItems: 'center',
                height: 30,
                px: 1.5,
                borderRadius: '7px',
                cursor: 'pointer',
                fontSize: 12.5,
                fontWeight: on ? 700 : 600,
                whiteSpace: 'nowrap',
                color: on ? 'primary.main' : 'text.secondary',
                bgcolor: on ? alpha(theme.palette.primary.main, 0.14) : 'transparent',
                border: '1px solid',
                borderColor: on ? 'primary.main' : 'divider',
              }}
            >
              {t(`order.kind.${k}`)}
            </Box>
          );
        })}
      </Stack>

      {/* 본문 */}
      <Box sx={{ px: 2.25, py: 2, display: 'flex', flexDirection: 'column', gap: 2, overflowY: 'auto' }}>
        <>
          {rejectsBox}

            {kind === 'sw' && (
              <>
                {/* 릴리즈 = 계열 → 버전 2단 */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.release')} />
                  <Box sx={{ display: 'grid', gridTemplateColumns: '1.4fr 1fr', gap: 1 }}>
                    <TextField
                      select
                      size="small"
                      value={lineId}
                      error={loadError}
                      helperText={loadError ? t('order.loadError') : undefined}
                      onChange={(e) => {
                        setLineId(e.target.value);
                        setReleaseId('');
                        setRejects([]);
                      }}
                      slotProps={{ select: { displayEmpty: true }, htmlInput: { 'data-order-line': true } }}
                    >
                      <MenuItem value="">
                        <Typography component="span" sx={{ color: 'text.disabled', fontSize: 13 }}>
                          {t('order.selectLine')}
                        </Typography>
                      </MenuItem>
                      {lines.map((l) => (
                        <MenuItem key={l.id} value={l.id}>
                          {l.name}
                        </MenuItem>
                      ))}
                    </TextField>
                    <TextField
                      select
                      size="small"
                      value={releaseId}
                      disabled={!currentLine}
                      onChange={(e) => {
                        setReleaseId(e.target.value);
                        setRejects([]);
                      }}
                      slotProps={{ select: { displayEmpty: true }, htmlInput: { 'data-order-version': true } }}
                    >
                      <MenuItem value="">
                        <Typography component="span" sx={{ color: 'text.disabled', fontSize: 13 }}>
                          {t('order.selectVersion')}
                        </Typography>
                      </MenuItem>
                      {(currentLine?.versions ?? []).map((v) => (
                        <MenuItem key={v.releaseId} value={v.releaseId}>
                          {v.version}
                        </MenuItem>
                      ))}
                    </TextField>
                  </Box>
                </Stack>

                {/* 대상 로봇 = 체크 목록 + 시리얼 직접 입력 */}
                <Stack spacing={0.875}>
                  <Stack direction="row" alignItems="center" spacing={0.875}>
                    <Typography sx={{ fontSize: 12.5, fontWeight: 700, color: 'text.secondary' }}>
                      {t('order.targets')}
                    </Typography>
                    <Box
                      sx={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        height: 17,
                        px: 0.75,
                        borderRadius: '9px',
                        fontSize: 10.5,
                        fontWeight: 700,
                        bgcolor: targets.length
                          ? alpha(theme.palette.primary.main, 0.14)
                          : 'action.hover',
                        color: targets.length ? 'primary.main' : 'text.disabled',
                      }}
                    >
                      {t('order.targetCount', { count: targets.length })}
                    </Box>
                  </Stack>

                  <Box
                    role="listbox"
                    aria-label={t('order.targets')}
                    sx={{
                      maxHeight: 200,
                      overflowY: 'auto',
                      border: '1px solid',
                      borderColor: 'divider',
                      borderRadius: 2,
                    }}
                  >
                    {roster.map((robot) => {
                      const on = targets.includes(robot.serialNumber);
                      const tone = robot.status ? STATUS_TONE[robot.status] : 'disabled';
                      const mark = modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
                      const markColor =
                        mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
                      return (
                        <Stack
                          key={robot.robotId}
                          role="option"
                          aria-selected={on}
                          direction="row"
                          alignItems="center"
                          spacing={1.125}
                          onClick={() => toggleTarget(robot.serialNumber)}
                          sx={{
                            px: 1.25,
                            py: 1,
                            cursor: 'pointer',
                            borderBottom: '1px solid',
                            borderColor: 'divider',
                            bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
                            '&:last-of-type': { borderBottom: 'none' },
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
                              borderRadius: '4px',
                              border: '1px solid',
                              borderColor: on ? 'primary.main' : 'divider',
                              bgcolor: on ? 'primary.main' : 'transparent',
                              color: '#fff',
                              fontSize: 11,
                              lineHeight: 1,
                            }}
                          >
                            {on ? '✓' : ''}
                          </Box>
                          <Typography
                            sx={{
                              fontSize: 12.5,
                              fontWeight: 700,
                              fontVariantNumeric: 'tabular-nums',
                              flex: 'none',
                            }}
                          >
                            {robot.serialNumber}
                          </Typography>
                          {mark && markColor && (
                            <Box
                              component="span"
                              sx={{
                                flex: 'none',
                                px: 0.625,
                                height: 16,
                                lineHeight: '16px',
                                borderRadius: 0.75,
                                fontSize: 10.5,
                                fontWeight: 600,
                                bgcolor: markColor,
                                color: '#fff',
                              }}
                            >
                              {t(mark.labelKey)}
                            </Box>
                          )}
                          <Box sx={{ flex: 1 }} />
                          <Chip
                            size="small"
                            label={robot.status ? t(`status.${robot.status}`) : t('status.unknown')}
                            color={tone === 'disabled' ? 'default' : tone}
                            variant={tone === 'disabled' ? 'outlined' : 'filled'}
                            sx={{ flex: 'none', height: 20, fontSize: 10.5 }}
                          />
                        </Stack>
                      );
                    })}
                  </Box>

                  <Stack direction="row" spacing={0.75}>
                    <TextField
                      size="small"
                      fullWidth
                      value={serial}
                      placeholder={t('order.serialPlaceholder')}
                      onChange={(e) => setSerial(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          addSerial();
                        }
                      }}
                      slotProps={{ htmlInput: { 'data-order-serial': true } }}
                    />
                    <Button
                      variant="outlined"
                      size="small"
                      onClick={addSerial}
                      startIcon={<AddIcon />}
                      sx={{ flex: 'none' }}
                    >
                      {t('order.serialAdd')}
                    </Button>
                  </Stack>

                  {extraChips.length > 0 && (
                    <Stack direction="row" spacing={0.75} sx={{ flexWrap: 'wrap', gap: 0.75 }}>
                      {extraChips.map((id) => (
                        <Chip
                          key={id}
                          label={id}
                          size="small"
                          onDelete={() => setTargets((cur) => cur.filter((x) => x !== id))}
                          deleteIcon={<CloseSmIcon />}
                          variant="outlined"
                          sx={{ height: 22, fontSize: 11.5, fontVariantNumeric: 'tabular-nums' }}
                        />
                      ))}
                    </Stack>
                  )}
                </Stack>
              </>
            )}

            {kind === 'move' && (
              <>
                {/* 목적지 = 지점 드롭다운 */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.move.destination')} provisional={t('order.provisional')} />
                  <LocationSelect
                    value={moveDest}
                    onChange={(id) => {
                      setMoveDest(id);
                      setRejects([]);
                    }}
                    options={locations}
                    placeholder={t('order.selectLocation')}
                    emptyHint={t('order.noLocations')}
                    dataAttr="data-order-dest"
                  />
                </Stack>

                {/* 지목 로봇 = 라디오(단일), 맨 위 「지목 없음」 기본 */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.move.pin')} />
                  <Box
                    role="radiogroup"
                    aria-label={t('order.move.pin')}
                    sx={{
                      maxHeight: 208,
                      overflowY: 'auto',
                      border: '1px solid',
                      borderColor: 'divider',
                      borderRadius: 2,
                    }}
                  >
                    {[{ serial: '' }, ...roster].map((row) => {
                      const rowSerial = 'robotId' in row ? row.serialNumber : row.serial;
                      const on = moveRobot === rowSerial;
                      const isNone = rowSerial === '';
                      const robot = 'robotId' in row ? row : null;
                      const tone = robot?.status ? STATUS_TONE[robot.status] : 'disabled';
                      const mark =
                        robot && modeIsTrustworthy(robot.runState) ? modeMark(robot.mode) : null;
                      const markColor =
                        mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
                      return (
                        <Stack
                          key={rowSerial || '__none__'}
                          role="radio"
                          aria-checked={on}
                          data-order-move-robot={rowSerial || 'none'}
                          direction="row"
                          alignItems="center"
                          spacing={1.125}
                          onClick={() => {
                            setMoveRobot(rowSerial);
                            setRejects([]);
                          }}
                          sx={{
                            px: 1.25,
                            py: 1,
                            cursor: 'pointer',
                            borderBottom: '1px solid',
                            borderColor: 'divider',
                            bgcolor: on ? alpha(theme.palette.primary.main, 0.1) : 'transparent',
                            '&:last-of-type': { borderBottom: 'none' },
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
                            {on && (
                              <Box
                                sx={{ width: 8, height: 8, borderRadius: '50%', bgcolor: 'primary.main' }}
                              />
                            )}
                          </Box>
                          {isNone ? (
                            <Typography sx={{ fontSize: 12.5, color: 'text.secondary' }}>
                              {t('order.move.pinNone')}
                            </Typography>
                          ) : (
                            <>
                              <Typography
                                sx={{
                                  fontSize: 12.5,
                                  fontWeight: 700,
                                  fontVariantNumeric: 'tabular-nums',
                                  flex: 'none',
                                }}
                              >
                                {robot!.serialNumber}
                              </Typography>
                              {mark && markColor && (
                                <Box
                                  component="span"
                                  sx={{
                                    flex: 'none',
                                    px: 0.625,
                                    height: 16,
                                    lineHeight: '16px',
                                    borderRadius: 0.75,
                                    fontSize: 10.5,
                                    fontWeight: 600,
                                    bgcolor: markColor,
                                    color: '#fff',
                                  }}
                                >
                                  {t(mark.labelKey)}
                                </Box>
                              )}
                              <Box sx={{ flex: 1 }} />
                              <Chip
                                size="small"
                                label={robot!.status ? t(`status.${robot!.status}`) : t('status.unknown')}
                                color={tone === 'disabled' ? 'default' : tone}
                                variant={tone === 'disabled' ? 'outlined' : 'filled'}
                                sx={{ flex: 'none', height: 20, fontSize: 10.5 }}
                              />
                            </>
                          )}
                        </Stack>
                      );
                    })}
                  </Box>
                </Stack>
              </>
            )}

            {kind === 'carry' && (
              <>
                {/* 출발 → 도착 = 한 줄 두 셀렉트(가운데 화살표 = 두 다리 계획) */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.carry.route')} provisional={t('order.provisional')} />
                  <Stack direction="row" alignItems="flex-start" spacing={0.75}>
                    <LocationSelect
                      value={carryOrigin}
                      onChange={(id) => {
                        setCarryOrigin(id);
                        setRejects([]);
                      }}
                      options={locations}
                      placeholder={t('order.carry.selectOrigin')}
                      emptyHint={t('order.noLocations')}
                      dataAttr="data-order-origin"
                    />
                    <Typography sx={{ fontSize: 16, color: 'text.disabled', lineHeight: '40px', flex: 'none' }}>
                      →
                    </Typography>
                    <LocationSelect
                      value={carryDest}
                      onChange={(id) => {
                        setCarryDest(id);
                        setRejects([]);
                      }}
                      options={locations}
                      placeholder={t('order.carry.selectDest')}
                      emptyHint={t('order.noLocations')}
                      dataAttr="data-order-dest"
                    />
                  </Stack>
                  {carrySameLocation && (
                    <Stack direction="row" alignItems="center" spacing={0.75} data-order-same-location>
                      <WarnIcon sx={{ fontSize: 13, color: 'error.main', flex: 'none' }} />
                      <Typography sx={{ fontSize: 11.5, color: 'error.main' }}>
                        {t('order.reject.sameLocation')}
                      </Typography>
                    </Stack>
                  )}
                </Stack>

                {/* 운반물 = 기준정보 드롭다운 */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.carry.payload')} />
                  <TextField
                    select
                    size="small"
                    fullWidth
                    value={carryPayload}
                    helperText={payloads.length === 0 ? t('order.carry.noPayloads') : undefined}
                    onChange={(e) => {
                      setCarryPayload(e.target.value);
                      setRejects([]);
                    }}
                    slotProps={{ select: { displayEmpty: true }, htmlInput: { 'data-order-payload': true } }}
                  >
                    <MenuItem value="">
                      <Typography component="span" sx={{ color: 'text.disabled', fontSize: 13 }}>
                        {t('order.carry.selectPayload')}
                      </Typography>
                    </MenuItem>
                    {payloads.map((p) => (
                      <MenuItem key={p.id} value={p.name}>
                        {p.name}
                      </MenuItem>
                    ))}
                  </TextField>
                </Stack>
              </>
            )}

            {kind === 'job' && (
              <>
                {/* 작업양식 = 기준정보 드롭다운 */}
                <Stack spacing={0.875}>
                  <FieldLabel text={t('order.job.template')} />
                  <TextField
                    select
                    size="small"
                    fullWidth
                    value={jobTemplateId}
                    helperText={jobTemplates.length === 0 ? t('order.job.noTemplates') : undefined}
                    onChange={(e) => {
                      setJobTemplateId(e.target.value);
                      setJobBindings({});
                      setRejects([]);
                    }}
                    slotProps={{ select: { displayEmpty: true }, htmlInput: { 'data-order-template': true } }}
                  >
                    <MenuItem value="">
                      <Typography component="span" sx={{ color: 'text.disabled', fontSize: 13 }}>
                        {t('order.job.selectTemplate')}
                      </Typography>
                    </MenuItem>
                    {jobTemplates.map((jt) => (
                      <MenuItem key={jt.id} value={jt.id}>
                        {jt.name}
                      </MenuItem>
                    ))}
                  </TextField>
                </Stack>

                {/* 자리 = 고른 양식의 {…} 만큼 입력 칸. 서버가 파생한 목록이라
                    콘솔은 파싱하지 않는다. 자리가 없는 양식은 그대로 제출된다. */}
                {currentJobTemplate &&
                  (jobPlaceholders.length > 0 ? (
                    <Stack spacing={0.875}>
                      <FieldLabel text={t('order.job.bindings')} />
                      {jobPlaceholders.map((name) => (
                        <TextField
                          key={name}
                          size="small"
                          fullWidth
                          label={name}
                          value={jobBindings[name] ?? ''}
                          onChange={(e) => {
                            const v = e.target.value;
                            setJobBindings((cur) => ({ ...cur, [name]: v }));
                            setRejects([]);
                          }}
                          slotProps={{ htmlInput: { 'data-order-binding': name } }}
                        />
                      ))}
                    </Stack>
                  ) : (
                    <Typography
                      data-order-no-bindings
                      sx={{ fontSize: 12, color: 'text.secondary' }}
                    >
                      {t('order.job.noBindings')}
                    </Typography>
                  ))}
              </>
            )}
          </>
      </Box>

      {/* 푸터 */}
      <Stack
        direction="row"
        justifyContent="flex-end"
        spacing={1}
        sx={{ px: 2.25, py: 1.5, borderTop: '1px solid', borderColor: 'divider' }}
      >
        <Button variant="outlined" color="inherit" onClick={onClose} sx={{ minWidth: 72 }}>
          {t('order.cancel')}
        </Button>
        <Button data-order-submit variant="contained" onClick={submit} disabled={submitting}>
          {t('order.submit')}
        </Button>
      </Stack>
    </Dialog>
  );
}
