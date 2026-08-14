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
import type { Robot } from './fleetTypes';
import { STATUS_TONE, modeIsTrustworthy, modeMark } from './robotStatus';
import { submitSwUpdateOrder } from './orderApi';

type SwRelease = components['schemas']['SwRelease'];

/** 한 계열과 그 계열이 가진 버전들 — `/sw-releases` 한 번을 계열별로 묶은 것. */
interface ReleaseLine {
  /** 계열 id(`package_id`). */
  id: string;
  /** 계열 이름(모델). */
  name: string;
  /** 등록 최신순 버전 — 각 항목이 서버로 보낼 `release_id` 를 든다. */
  versions: { version: string; releaseId: string }[];
}

/** 주문 종류 탭 — 이번 슬라이스는 **SW 업데이트만** 폼이 있다(TASK-064 ④-d). */
const ORDER_KINDS = ['carry', 'move', 'job', 'sw'] as const;
type OrderKind = (typeof ORDER_KINDS)[number];

export interface OrderDialogProps {
  open: boolean;
  onClose: () => void;
  /** 대상 선택에 쓰는 라이브 로스터 — 로스터와 같은 어휘(시리얼·모드·상태)로 고른다. */
  robots: Robot[];
  /** 제출 성공 시 부모가 운영 현황에 띄울 한 줄. */
  onSubmitted: (notice: string) => void;
}

/**
 * 관제 [+ 주문 추가] → **SW 업데이트 주문** 다이얼로그 (TASK-064 ④-d, 이월 B11).
 *
 * 릴리즈(계열→버전)와 대상 로봇을 골라 Fleet 의 `POST /orders` 로 제출한다.
 * 거부는 **제출 시 서버가 판정**해 제자리에서 보여 준다(시안 §공통 규칙
 * 「예외는 그 순간에」) — 다만 화면이 이미 아는 두 가지(릴리즈/대상 누락 ·
 * 함대에 없는 시리얼)는 왕복 없이 먼저 잡고, 서버만 아는 「정비 지점 없음」은
 * 응답으로 받아 읽는다.
 */
export default function OrderDialog({ open, onClose, robots, onSubmitted }: OrderDialogProps) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();

  const [kind, setKind] = useState<OrderKind>('sw');
  const [lineId, setLineId] = useState('');
  const [releaseId, setReleaseId] = useState('');
  const [targets, setTargets] = useState<string[]>([]);
  const [serial, setSerial] = useState('');
  const [rejects, setRejects] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);

  const [lines, setLines] = useState<ReleaseLine[]>([]);
  const [loadError, setLoadError] = useState(false);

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
    setRejects([]);
  }, []);

  // 열릴 때 릴리즈 카탈로그를 한 번 읽어 계열→버전으로 묶는다. `/sw-releases`
  // 한 행이 계열(package)·버전·release_id 를 다 실어, 계열 목록도 여기서 나온다.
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
    return () => {
      alive = false;
    };
  }, [open, reset]);

  const currentLine = useMemo(() => lines.find((l) => l.id === lineId) ?? null, [lines, lineId]);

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
    const line = currentLine;
    const local: string[] = [];
    if (!line || !releaseId) local.push(t('order.reject.releaseRequired'));
    if (targets.length === 0) local.push(t('order.reject.targetRequired'));
    // 함대에 없는 시리얼은 화면이 안다 — 로봇별로 먼저 잡는다(직접 입력의 오타 자리).
    for (const id of targets) {
      if (!fleetSerials.has(id)) local.push(t('order.reject.unknownRobot', { serial: id }));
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
      const version = line!.versions.find((v) => v.releaseId === releaseId)?.version ?? '';
      const receipt = await submitSwUpdateOrder({ releaseId, robots: targets }, token);
      if (receipt.accepted) {
        onSubmitted(
          t('order.notice', {
            line: line!.name,
            version,
            count: receipt.missionCount ?? targets.length,
          }),
        );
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
  }, [currentLine, releaseId, targets, fleetSerials, onClose, onSubmitted, t]);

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

      {/* 종류 탭 — 이번 슬라이스는 SW 업데이트만, 나머지는 자리표시 */}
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
        {kind !== 'sw' ? (
          <Typography sx={{ py: 3, textAlign: 'center', fontSize: 12.5, color: 'text.disabled' }}>
            {t('order.otherStub')}
          </Typography>
        ) : (
          <>
            {/* 거부 박스 — 제출 시 판정이 여기로 돌아온다 */}
            {rejects.length > 0 && (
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
                    <Typography sx={{ fontSize: 12, lineHeight: 1.5, color: 'error.main' }}>
                      {msg}
                    </Typography>
                  </Stack>
                ))}
              </Stack>
            )}

            {/* 릴리즈 = 계열 → 버전 2단 */}
            <Stack spacing={0.875}>
              <Typography sx={{ fontSize: 12.5, fontWeight: 700, color: 'text.secondary' }}>
                {t('order.release')}
              </Typography>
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
                  const markColor = mark && (theme.palette.mode === 'dark' ? mark.colorDark : mark.color);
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
                        sx={{ fontSize: 12.5, fontWeight: 700, fontVariantNumeric: 'tabular-nums', flex: 'none' }}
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
        <Button
          data-order-submit
          variant="contained"
          onClick={submit}
          disabled={submitting || kind !== 'sw'}
        >
          {t('order.submit')}
        </Button>
      </Stack>
    </Dialog>
  );
}
