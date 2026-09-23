import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  LinearProgress,
  Menu,
  MenuItem,
  Stack,
  Step,
  StepLabel,
  Stepper,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  CheckCircle as DoneIcon,
  ErrorOutline as FailedIcon,
  ExpandMore as ExpandMoreIcon,
  RadioButtonUnchecked as WaitingIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import FilePickField from '../../components/master/FilePickField';
import { withUnit } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import { formatFileSize } from './swPackageMeta';
import { awaitMapVersionJob } from './mapVersionJobs';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';

type ImportAnalysis = components['schemas']['ImportAnalysis'];
type MapVersion = components['schemas']['MapVersion'];
type MapVersionJob = components['schemas']['MapVersionJob'];
type LayerSemantic = components['schemas']['LayerSemantic'];

/**
 * 생성 단계 체크리스트 — **서버가 보고하는 단계**에 대응한다(ADR-028 §7).
 *
 * `convert` 는 요청 안에서 이미 끝난 몫(파싱·매핑 해석·해시)이라 작업이 생긴
 * 시점에 완료다. 나머지 둘은 작업의 `rendering` / `storing` 을 그대로 비춘다 —
 * 경과 시간으로 추정하지 않는다.
 */
const GENERATE_TASKS = ['convert', 'tiles', 'store'] as const;

/** 작업 상태 → 지금 진행 중인 체크리스트 항목의 인덱스. */
const STAGE_INDEX: Record<string, number> = {
  rendering: 1,
  storing: 2,
  completed: GENERATE_TASKS.length,
};

/** 서버 `MAX_UPLOAD_BYTES` (64 MiB) — multipart 오버헤드 몫을 빼 경계 413 을 피한다. */
const MAX_FILE_BYTES = 64 * 1024 * 1024 - 64 * 1024;

const STEPS = ['upload', 'mapping', 'crs', 'generate'] as const;
type Step = (typeof STEPS)[number];
/** 「+ 추가」가 파일을 이미 스테이징해 넘겼을 때 — 업로드 단계가 없다. */
const STAGED_STEPS = ['mapping', 'crs', 'generate'] as const satisfies readonly Step[];
const STAGED_RASTER_STEPS = ['crs', 'generate'] as const satisfies readonly Step[];

/**
 * 래스터(PNG)는 **레이어 매핑 단계가 없다** — 이미지 한 장에는 분류할 레이어가
 * 없으므로(서버도 빈 `layer_mapping` 만 받는다) 아무것도 못 하는 단계를 남기지
 * 않고 건너뛴다. 도면 미리보기는 좌표계 단계에도 선다.
 */
const RASTER_STEPS = ['upload', 'crs', 'generate'] as const satisfies readonly Step[];

const SEMANTICS: LayerSemantic[] = ['structure', 'drawing', 'excluded'];

/** 시안의 3색 문법 — 벽=primary, 도면=secondary, 제외=중립. */
const SEMANTIC_COLOR: Record<LayerSemantic, 'primary' | 'secondary' | 'default'> = {
  structure: 'primary',
  drawing: 'secondary',
  excluded: 'default',
};

/** 오른쪽 미리보기 칸 폭 — 매핑 · 좌표계 두 단계가 같은 자리에 같은 그림을 둔다. */
const ASIDE_WIDTH = 400;

/**
 * 스테이징된 도면의 개요 이미지. 발행에 쓰는 것과 **같은 래스터라이저의 z0
 * 타일**이라, 매핑을 정하는 동안 보는 것이 플레이스홀더가 아니라 실제 도면이다.
 *
 * 타일과 같은 이유로 인증 뒤에 있어 `<img src>` 로 직접 못 받는다 — blob 으로
 * 받아 objectURL 로 넘기고, 언마운트 시 회수한다.
 */
function DrawingPreview({ importId, caption }: { importId: string; caption: string }) {
  const [url, setUrl] = useState<string | null>(null);

  useEffect(() => {
    let objectUrl: string | null = null;
    let cancelled = false;
    void apiClient
      .getBlob(`/map-imports/${importId}/preview`)
      .then((blob) => {
        if (cancelled) return;
        objectUrl = URL.createObjectURL(blob);
        setUrl(objectUrl);
      })
      .catch(() => {
        /* 미리보기는 부가 정보다 — 실패해도 매핑을 막지 않는다. */
      });
    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [importId]);

  return (
    <Stack spacing={1}>
      <Box
        sx={{
          aspectRatio: '4 / 3',
          borderRadius: 1.5,
          border: 1,
          borderColor: 'divider',
          bgcolor: 'probe.bgSubtle',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          overflow: 'hidden',
        }}
      >
        {url ? (
          <Box
            component="img"
            src={url}
            alt={caption}
            sx={{
              maxWidth: '100%',
              maxHeight: '100%',
              // 타일과 같은 이유로 어두운 테마에서는 한 벌을 반전해 읽는다.
              filter: (theme) =>
                theme.palette.mode === 'dark' ? 'invert(1) hue-rotate(180deg)' : 'none',
            }}
          />
        ) : (
          <CircularProgress size={20} />
        )}
      </Box>
      <Typography variant="caption" color="probe.textFaint" align="center">
        {caption}
      </Typography>
    </Stack>
  );
}

/** DXF `$INSUNITS` 가 없을 때 고를 수 있는 환산 프리셋. */
const UNIT_PRESETS = [
  { key: 'mm', scale: 0.001 },
  { key: 'cm', scale: 0.01 },
  { key: 'm', scale: 1 },
  { key: 'inch', scale: 0.0254 },
  { key: 'ft', scale: 0.3048 },
] as const;

/** 좌표계 칸은 적는 동안 글자로 든다 — 「0.」 · 「-」 를 치는 순간 지워지지 않게. */
interface CrsForm {
  /** 「직접 입력」을 골랐는가 — 프리셋과 같은 값을 적어도 칸이 사라지지 않는다. */
  custom: boolean;
  unitScale: string;
  originX: string;
  originY: string;
  yAxisDown: boolean;
}

function crsFrom(source: ImportAnalysis | null): CrsForm {
  return {
    // 이미지는 단위를 모른다 — 축척은 늘 사람이 적는다(픽셀당 미터).
    custom: source?.source_format === 'PNG',
    unitScale: String(source?.detected_unit_scale ?? 1),
    originX: '0',
    originY: '0',
    yAxisDown: false,
  };
}

function parseNumber(text: string): number | null {
  if (text.trim() === '') return null;
  const n = Number(text.trim());
  return Number.isFinite(n) ? n : null;
}

export interface BackgroundImportWizardProps {
  /** 새 버전을 받을 배경 — 위저드는 **새 버전 전용**이다(새 배경은 「+ 추가」가 만든다). */
  mapId: string;
  mapName: string;
  /** 발행하면 서는 버전 번호 — 머리 띠가 말한다. */
  nextVersionNo: number;
  onClose: () => void;
  /** 발행 성공 직후 — 목록/계보 새로고침용. */
  onPublished: (version: MapVersion) => void;
  /** 완료 화면의 "배경 목록에서 보기" — 닫고 방금 발행한 배경을 선택한다. */
  onBrowseList: () => void;
  /**
   * 「+ 추가」 다이얼로그가 배경을 만들고 파일을 스테이징한 채 넘긴 것 — 업로드 단계를
   * 건너뛰고 레이어 매핑(래스터는 좌표계)부터 연다(시안 `MapMasterDetail` #191).
   */
  initialStaged?: { file: File; analysis: ImportAnalysis } | null;
}

/**
 * 배경 임포트 위저드 (ADR-028, TASK-059B 스트림 B · 시안 `BackgroundImportWizard`).
 *
 * **배경 페이지를 교체하는 전면 화면**이다(규칙 10 · 11) — 머리 띠(닫기 · 대상) · 단계 · 본문 ·
 * 바닥 푸터가 서 있고 본문만 바뀐다. 단계마다 높이가 들썩이지 않고, 레이어 표는 본문 안에서
 * 스크롤한다. 배경 편집기와 같은 머리 띠 관용구다.
 *
 * 4단계: 파일 업로드 → 레이어 매핑 → 좌표계 → 생성. 서버 계약은 2-스텝이다(ADR-028):
 * 업로드는 스테이징 + 레이어 인벤토리만 돌려주고(행 생성 없음), 발행이 재파싱·렌더·해시를
 * 수행한다. 그래서 ①~③은 순수 입력 수집이고 부수효과는 ④에서 한 번만 일어난다.
 *
 * **진행 표시(#108, ADR-028 §7)**: 발행 요청은 `202` + 작업 리소스를 즉시 돌려주고,
 * 위저드가 그 작업을 폴링한다. 체크리스트는 서버가 보고한 단계를 그대로 비춘다.
 */
export default function BackgroundImportWizard({
  mapId,
  mapName,
  nextVersionNo,
  onClose,
  onPublished,
  onBrowseList,
  initialStaged,
}: BackgroundImportWizardProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');

  const staged = initialStaged ?? null;
  const [step, setStep] = useState<Step>(
    staged ? (staged.analysis.source_format === 'PNG' ? 'crs' : 'mapping') : 'upload',
  );

  const [file, setFile] = useState<File | null>(staged?.file ?? null);
  const [analysis, setAnalysis] = useState<ImportAnalysis | null>(staged?.analysis ?? null);
  const [staging, setStaging] = useState(false);
  const [fileError, setFileError] = useState<string | null>(null);

  const [semantics, setSemantics] = useState<Record<string, LayerSemantic>>(() =>
    staged
      ? Object.fromEntries(staged.analysis.layers.map((layer) => [layer.name, layer.suggested_semantic]))
      : {},
  );
  const [bulkAnchor, setBulkAnchor] = useState<HTMLElement | null>(null);

  const [crs, setCrs] = useState<CrsForm>(() => crsFrom(staged?.analysis ?? null));
  const unitScale = parseNumber(crs.unitScale);
  const originX = parseNumber(crs.originX);
  const originY = parseNumber(crs.originY);

  const [phase, setPhase] = useState<'idle' | 'running' | 'done' | 'failed'>('idle');
  const [published, setPublished] = useState<MapVersion | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  /** 서버가 마지막으로 보고한 작업 단계 — 체크리스트의 유일한 근거. */
  const [jobStatus, setJobStatus] = useState<string | null>(null);
  /** 언마운트 후에도 폴링이 계속 도는 것을 막는다. */
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const isRaster = analysis?.source_format === 'PNG';
  const steps: readonly Step[] = staged
    ? isRaster
      ? STAGED_RASTER_STEPS
      : STAGED_STEPS
    : isRaster
      ? RASTER_STEPS
      : STEPS;
  const stepIndex = Math.max(0, steps.indexOf(step));

  const pickFile = useCallback(
    async (picked: File) => {
      if (picked.size > MAX_FILE_BYTES) {
        setFileError(t('backgrounds.import.errors.tooLarge'));
        return;
      }
      setFileError(null);
      setFile(picked);
      setStaging(true);
      try {
        const body = new FormData();
        body.set('file', picked);
        const next = await apiClient.postForm<ImportAnalysis>('/map-imports', body);
        setAnalysis(next);
        // 미매핑 기본값은 서버와 같은 값(도면)에서 출발한다 — 벽으로 조용히
        // 승격되는 일이 없어야 한다(ADR-028 §5).
        setSemantics(Object.fromEntries(next.layers.map((layer) => [layer.name, layer.suggested_semantic])));
        setCrs(crsFrom(next));
      } catch (error) {
        setFile(null);
        setAnalysis(null);
        setFileError(error instanceof Error ? error.message : String(error));
      } finally {
        setStaging(false);
      }
    },
    [t],
  );

  const counts = useMemo(() => {
    const tally: Record<LayerSemantic, number> = { structure: 0, drawing: 0, excluded: 0 };
    for (const value of Object.values(semantics)) tally[value] += 1;
    return tally;
  }, [semantics]);

  /**
   * 현장 범위 미리보기 — 원본 바운딩 박스에 좌표계를 적용한 값.
   *
   * 발행되는 실제 범위는 **서버가** 제외 레이어를 뺀 기하로 산출한다(ADR-028 §6) —
   * 제외 레이어가 가장자리에 있으면 이 값보다 작아질 수 있다(툴팁이 말한다).
   */
  const previewExtent = useMemo(() => {
    if (!analysis || unitScale === null || originX === null || originY === null) return null;
    const bounds = analysis.source_bounds;
    const xs = [bounds.min_x, bounds.max_x].map((x) => x * unitScale + originX);
    const ys = [bounds.min_y, bounds.max_y].map((y) => (crs.yAxisDown ? -y : y) * unitScale + originY);
    return {
      width: Math.abs(xs[1] - xs[0]),
      height: Math.abs(ys[1] - ys[0]),
    };
  }, [analysis, unitScale, originX, originY, crs.yAxisDown]);

  const canLeaveUpload = !!analysis && !staging;
  // 벡터는 반입할 기하가 남아 있어야 하고, 래스터는 이미지 자체가 기하다 —
  // 남는 조건은 축척뿐(이미지는 자기 크기를 말해주지 않는다).
  const crsValid = unitScale !== null && unitScale > 0 && originX !== null && originY !== null;
  const canPublish = crsValid && (isRaster || counts.structure + counts.drawing > 0);

  const applyBulk = (semantic: LayerSemantic) => {
    setBulkAnchor(null);
    // '나머지' = **미매핑 레이어만**(#102 확정) — 이미 지정한 매핑을 조용히
    // 되돌리지 않는다. 여기서 미매핑 = 아직 기본값(도면) 그대로인 레이어.
    setSemantics((prev) => {
      const next = { ...prev };
      for (const layer of analysis?.layers ?? []) {
        if (next[layer.name] === layer.suggested_semantic) next[layer.name] = semantic;
      }
      return next;
    });
  };

  const publish = async () => {
    if (!analysis || unitScale === null || originX === null || originY === null) return;
    setStep('generate');
    setPhase('running');
    setFailure(null);
    setJobStatus(null);
    try {
      const job = await apiClient.post<MapVersionJob>(`/maps/${mapId}/versions`, {
        import_id: analysis.import_id,
        source_filename: analysis.source_filename,
        layer_mapping: Object.entries(semantics).map(([layer, semantic]) => ({ layer, semantic })),
        crs: {
          unit_scale: unitScale,
          origin_x: originX,
          origin_y: originY,
          y_axis_down: crs.yAxisDown,
        },
      });
      setJobStatus(job.status);
      // 실패는 서버가 작업에 적어 둔 사유를 그대로 올린다 — 렌더 중 터진 일에는 응답할 요청이 없다.
      const version = await awaitMapVersionJob(mapId, job, {
        onStatus: setJobStatus,
        isAlive: () => alive.current,
        failedText: t('backgrounds.import.generate.failedTitle'),
      });
      if (!alive.current) return;
      setPublished(version);
      setJobStatus('completed');
      setPhase('done');
      onPublished(version);
    } catch (error) {
      if (!alive.current) return;
      setFailure(error instanceof Error ? error.message : String(error));
      setPhase('failed');
    }
  };

  /**
   * 체크리스트 한 항목의 상태 — 서버 단계보다 앞선 항목은 완료, 그 항목은 진행
   * (실패면 실패), 뒤는 대기. 작업이 생기기 전에 실패하면 첫 항목에 실패를 세운다.
   */
  const taskState = (index: number): 'done' | 'active' | 'failed' | 'waiting' => {
    if (phase === 'done') return 'done';
    const stage = jobStatus ? (STAGE_INDEX[jobStatus] ?? 0) : 0;
    if (index < stage) return 'done';
    if (index > stage) return 'waiting';
    if (phase === 'failed') return 'failed';
    return phase === 'running' ? 'active' : 'waiting';
  };

  const running = phase === 'running';
  const setCrsField = (patch: Partial<CrsForm>) => setCrs((prev) => ({ ...prev, ...patch }));
  const preset = crs.custom ? undefined : UNIT_PRESETS.find((p) => p.scale === unitScale);

  const fileSummary = analysis && (
    <>
      <Chip label={analysis.source_format} color="primary" variant="outlined" />
      <Chip label={formatFileSize(analysis.source_size_bytes)} />
      {!isRaster && (
        <Chip
          label={
            analysis.detected_unit_scale
              ? t('backgrounds.import.upload.detectedUnit', { scale: analysis.detected_unit_scale })
              : t('backgrounds.import.upload.unitlessDrawing')
          }
        />
      )}
      <Chip label={t('backgrounds.import.upload.layerCount', { count: analysis.layers.length })} />
    </>
  );

  return (
    <Stack
      data-testid="background-import"
      sx={{
        flex: 1,
        minWidth: 0,
        minHeight: 0,
        border: 1,
        borderColor: 'divider',
        borderRadius: 2.5,
        overflow: 'hidden',
        bgcolor: 'background.paper',
      }}
    >
      {/* 머리 띠 — 편집기와 같은 관용구: 닫기 · 제목 · 대상. 생성 중에는 닫을 수 없다. */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={1.25}
        sx={{ flex: 'none', px: 2, height: 56, borderBottom: 1, borderColor: 'divider' }}
      >
        <Button variant="outlined" color="inherit" onClick={onClose} disabled={running} sx={{ whiteSpace: 'nowrap' }}>
          {tc('action.close')}
        </Button>
        <Typography variant="subtitle1" component="h2" fontWeight={700} noWrap>
          {t('backgrounds.import.title')}
        </Typography>
        <Chip
          label={t('backgrounds.import.targetVersion', { name: mapName, version: nextVersionNo })}
          data-testid="background-import-target"
          sx={{ minWidth: 0 }}
        />
      </Stack>

      <Box sx={{ flex: 'none', px: 3, py: 2, borderBottom: 1, borderColor: 'divider' }}>
        <Stepper activeStep={stepIndex} sx={{ maxWidth: 720, mx: 'auto' }}>
          {steps.map((name) => (
            <Step key={name}>
              <StepLabel>{t(`backgrounds.import.steps.${name}`)}</StepLabel>
            </Step>
          ))}
        </Stepper>
      </Box>

      <Box sx={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }}>
        {step === 'upload' && (
          <Scroll>
            <Stack spacing={2} sx={{ maxWidth: 720, mx: 'auto' }}>
              {/* 포맷은 고르는 것이 아니라 올린 파일이 정한다 — 서버가 바이트로 판별하고, 파일 줄의 칩이 그 결과다. */}
              <FilePickField
                label={t('backgrounds.add.file')}
                required
                accept=".dxf,.png"
                file={analysis ? file : null}
                fileName={analysis?.source_filename}
                testId="background-import-file-input"
                error={fileError}
                onPick={(picked) => void pickFile(picked)}
                summary={fileSummary}
              />
              {staging && <LinearProgress />}
            </Stack>
          </Scroll>
        )}

        {step === 'mapping' && analysis && (
          <Stack direction="row" spacing={3} sx={{ flex: 1, minHeight: 0, p: 3 }}>
            <Stack spacing={1.5} sx={{ flex: 1, minWidth: 0, minHeight: 0 }}>
              <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
                {SEMANTICS.map((semantic) => (
                  <Chip
                    key={semantic}
                    variant={semantic === 'excluded' ? 'filled' : 'outlined'}
                    color={SEMANTIC_COLOR[semantic]}
                    label={`${t(`backgrounds.import.semantics.${semantic}`)} ${counts[semantic]}`}
                  />
                ))}
                <Box sx={{ flex: 1 }} />
                {/* 시안은 단일 버튼("나머지 모두 도면으로")이지만, 나머지 두 구분도 같은 규칙으로
                    필요해 메뉴로 연다. 무엇이 「나머지」인지는 툴팁이 말한다. */}
                <Tooltip title={t('backgrounds.import.mapping.bulkScope')}>
                  <Button variant="outlined" color="inherit" endIcon={<ExpandMoreIcon />} onClick={(e) => setBulkAnchor(e.currentTarget)}>
                    {t('backgrounds.import.mapping.bulkTo', { semantic: t('backgrounds.import.semantics.drawing') })}
                  </Button>
                </Tooltip>
                <Menu anchorEl={bulkAnchor} open={!!bulkAnchor} onClose={() => setBulkAnchor(null)}>
                  {(['drawing', 'structure', 'excluded'] as LayerSemantic[]).map((semantic) => (
                    <MenuItem key={semantic} onClick={() => applyBulk(semantic)}>
                      {t('backgrounds.import.mapping.bulkTo', { semantic: t(`backgrounds.import.semantics.${semantic}`) })}
                    </MenuItem>
                  ))}
                </Menu>
              </Stack>

              {/* 레이어 표는 본문 안에서 스크롤한다 — 머리 줄은 서 있다. */}
              <Box sx={{ flex: 1, minHeight: 0, overflow: 'auto', border: 1, borderColor: 'divider', borderRadius: 1.5 }}>
                <Table stickyHeader>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('backgrounds.import.mapping.layer')}</TableCell>
                      <TableCell width={110} align="right">
                        {t('backgrounds.import.mapping.entities')}
                      </TableCell>
                      <TableCell width={48} />
                      <TableCell width={190}>{t('backgrounds.import.mapping.semantic')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {analysis.layers.map((layer) => {
                      const semantic = semantics[layer.name] ?? 'drawing';
                      return (
                        <TableRow key={layer.name}>
                          <TableCell sx={{ fontSize: fs.label }}>{layer.name}</TableCell>
                          <TableCell align="right" sx={{ fontVariantNumeric: 'tabular-nums' }}>
                            {layer.entity_count}
                          </TableCell>
                          <TableCell>
                            {/* DXF 레이어 색 — 같은 이름 계열 레이어를 눈으로 가른다. */}
                            <Box
                              aria-hidden
                              sx={{
                                width: 14,
                                height: 14,
                                borderRadius: 0.75,
                                border: 1,
                                borderColor: 'divider',
                                bgcolor: layer.color,
                                mx: 'auto',
                              }}
                            />
                          </TableCell>
                          <TableCell>
                            <TextField
                              select
                              fullWidth
                              value={semantic}
                              onChange={(e) =>
                                setSemantics((prev) => ({ ...prev, [layer.name]: e.target.value as LayerSemantic }))
                              }
                              slotProps={{
                                htmlInput: {
                                  'aria-label': `${layer.name} ${t('backgrounds.import.mapping.semantic')}`,
                                },
                              }}
                              sx={{
                                '& .MuiSelect-select': {
                                  fontWeight: 600,
                                  color: semantic === 'excluded' ? 'text.secondary' : `${SEMANTIC_COLOR[semantic]}.main`,
                                },
                              }}
                            >
                              {SEMANTICS.map((option) => (
                                <MenuItem key={option} value={option}>
                                  {t(`backgrounds.import.semantics.${option}`)}
                                </MenuItem>
                              ))}
                            </TextField>
                          </TableCell>
                        </TableRow>
                      );
                    })}
                  </TableBody>
                </Table>
              </Box>
            </Stack>
            <Aside>
              <DrawingPreview importId={analysis.import_id} caption={t('backgrounds.import.mapping.preview')} />
              <Typography variant="caption" color="text.secondary">
                {t('backgrounds.import.mapping.unmappedDefault')}
              </Typography>
            </Aside>
          </Stack>
        )}

        {step === 'crs' && (
          <Stack direction="row" spacing={3} sx={{ flex: 1, minHeight: 0, p: 3, overflow: 'auto' }}>
            {/* 입력 칸은 640 까지 — 미리보기는 매핑 단계와 같은 오른쪽 자리에 선다. */}
            <Stack spacing={2} sx={{ flex: 1, minWidth: 0, '& > *': { maxWidth: 640 } }}>
              {isRaster && <Alert severity="info">{t('backgrounds.import.crs.rasterNotice')}</Alert>}
              <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 2, alignItems: 'start' }}>
                {/* 단위 = 콤보 하나 + 「직접 입력」 탈출구(규칙 23) — 칸은 그것을 고를 때만 선다(규칙 24). */}
                <TextField
                  select
                  fullWidth
                  label={t('backgrounds.import.crs.unitPreset')}
                  value={preset?.key ?? 'custom'}
                  onChange={(e) => {
                    const next = UNIT_PRESETS.find((p) => p.key === e.target.value);
                    setCrsField(next ? { custom: false, unitScale: String(next.scale) } : { custom: true });
                  }}
                >
                  {UNIT_PRESETS.map((option) => (
                    <MenuItem key={option.key} value={option.key}>
                      {t(`backgrounds.import.crs.units.${option.key}`)}
                    </MenuItem>
                  ))}
                  <MenuItem value="custom">{t('backgrounds.import.crs.custom')}</MenuItem>
                </TextField>
                {preset ? (
                  <Box />
                ) : (
                  <TextField
                    fullWidth
                    {...withUnit(t('backgrounds.import.crs.unitScale'), { htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal' } })}
                    value={crs.unitScale}
                    onChange={(e) => setCrsField({ unitScale: e.target.value })}
                    error={!(unitScale !== null && unitScale > 0)}
                  />
                )}
                <TextField
                  fullWidth
                  {...withUnit(t('backgrounds.import.crs.originX'), { htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal' } })}
                  value={crs.originX}
                  onChange={(e) => setCrsField({ originX: e.target.value })}
                  error={originX === null}
                />
                <TextField
                  fullWidth
                  {...withUnit(t('backgrounds.import.crs.originY'), { htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal' } })}
                  value={crs.originY}
                  onChange={(e) => setCrsField({ originY: e.target.value })}
                  error={originY === null}
                />
                <Box>
                  <Typography variant="caption" fontWeight={600} color="text.secondary" component="div">
                    {t('backgrounds.import.crs.yAxis')}
                  </Typography>
                  <ToggleButtonGroup
                    exclusive
                    value={crs.yAxisDown ? 'down' : 'up'}
                    onChange={(_, value: 'up' | 'down' | null) => {
                      if (value) setCrsField({ yAxisDown: value === 'down' });
                    }}
                    sx={{ display: 'flex', mt: 0.5 }}
                  >
                    <ToggleButton value="up" sx={{ flex: 1 }}>
                      {t('backgrounds.import.crs.yAxisUp')}
                    </ToggleButton>
                    <ToggleButton value="down" sx={{ flex: 1 }}>
                      {t('backgrounds.import.crs.yAxisDown')}
                    </ToggleButton>
                  </ToggleButtonGroup>
                </Box>
              </Box>

              {previewExtent && (
                <Stack
                  direction="row"
                  alignItems="center"
                  justifyContent="space-between"
                  sx={{ p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1.5, bgcolor: 'probe.bgSubtle' }}
                >
                  {/* 미리보기인 까닭(서버가 제외 레이어를 빼고 다시 잰다)은 툴팁이 든다(규칙 4). */}
                  <Tooltip title={t('backgrounds.import.crs.extentPreviewNote')}>
                    <Typography variant="caption" fontWeight={600} color="text.secondary" sx={{ cursor: 'help' }}>
                      {t('backgrounds.import.crs.extentPreview')}
                    </Typography>
                  </Tooltip>
                  <Typography variant="subtitle1" fontWeight={700} sx={{ fontVariantNumeric: 'tabular-nums' }}>
                    {t('backgrounds.import.crs.extentValue', {
                      width: previewExtent.width.toFixed(1),
                      height: previewExtent.height.toFixed(1),
                    })}
                  </Typography>
                </Stack>
              )}
              <Typography variant="caption" color="text.secondary">
                {t('backgrounds.import.crs.fixedNotice')}
              </Typography>
            </Stack>
            {analysis && (
              <Aside>
                <DrawingPreview importId={analysis.import_id} caption={t('backgrounds.import.mapping.preview')} />
              </Aside>
            )}
          </Stack>
        )}

        {step === 'generate' && (
          <Scroll>
            <Stack spacing={2} sx={{ maxWidth: 720, mx: 'auto' }}>
              {phase === 'done' && published && (
                <>
                  <Alert severity="success" icon={<DoneIcon fontSize="inherit" />}>
                    <Typography variant="body2" fontWeight={700}>
                      {t('backgrounds.import.generate.doneTitle')}
                    </Typography>
                    <Typography variant="body2" sx={{ fontFamily: MONO_FONT, mt: 0.25 }}>
                      v{published.version_no} @{published.content_hash.slice(0, 8)}
                    </Typography>
                  </Alert>
                  <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(3, minmax(0, 1fr))', gap: 1.5 }}>
                    {(
                      [
                        {
                          key: 'extent',
                          value: t('backgrounds.import.crs.extentValue', {
                            width: (published.extent.max_x - published.extent.min_x).toFixed(1),
                            height: (published.extent.max_y - published.extent.min_y).toFixed(1),
                          }),
                        },
                        { key: 'tileLevels', value: `z0 – z${published.tile_max_zoom}` },
                        {
                          key: 'tileCount',
                          value: t('backgrounds.import.generate.tileCountValue', { count: published.tile_count }),
                        },
                        // `as const` — 없으면 key 가 string 으로 넓어져 i18n 템플릿 키가 타입 검사를 못 지난다.
                      ] as const
                    ).map((item) => (
                      <Box key={item.key} sx={{ p: 1.5, borderRadius: 1.5, border: 1, borderColor: 'divider', bgcolor: 'probe.bgSubtle' }}>
                        <Typography variant="caption" fontWeight={600} color="text.secondary">
                          {t(`backgrounds.import.generate.result.${item.key}`)}
                        </Typography>
                        <Typography variant="subtitle1" fontWeight={700}>
                          {item.value}
                        </Typography>
                      </Box>
                    ))}
                  </Box>
                </>
              )}
              {phase === 'failed' && (
                <Alert severity="error">
                  <Typography variant="body2" fontWeight={700}>
                    {t('backgrounds.import.generate.failedTitle')}
                  </Typography>
                  <Typography variant="caption" component="div" sx={{ mt: 0.5 }}>
                    {failure}
                  </Typography>
                </Alert>
              )}

              <Stack spacing={1.25} sx={{ p: 2, border: 1, borderColor: 'divider', borderRadius: 1.5 }}>
                {GENERATE_TASKS.map((task, index) => {
                  const state = taskState(index);
                  return (
                    <Stack key={task} direction="row" spacing={1.5} alignItems="center">
                      {state === 'done' ? (
                        <DoneIcon color="success" fontSize="small" />
                      ) : state === 'failed' ? (
                        <FailedIcon color="error" fontSize="small" />
                      ) : state === 'active' ? (
                        <CircularProgress size={16} />
                      ) : (
                        <WaitingIcon color="disabled" fontSize="small" />
                      )}
                      <Typography variant="body2" color={state === 'waiting' ? 'probe.textFaint' : 'text.primary'}>
                        {t(`backgrounds.import.generate.tasks.${task}`)}
                      </Typography>
                    </Stack>
                  );
                })}
              </Stack>
              {running && <LinearProgress />}
            </Stack>
          </Scroll>
        )}
      </Box>

      {/* 바닥 푸터 — 늘 선다(높이 고정). 생성 중에는 버튼 없이 사유 한 줄: 닫을 수 없다. */}
      <Stack
        direction="row"
        alignItems="center"
        spacing={1.25}
        sx={{ flex: 'none', px: 2.5, minHeight: 60, borderTop: 1, borderColor: 'divider' }}
      >
        {running ? (
          <Typography variant="body2" color="text.secondary">
            {t('backgrounds.import.generate.runningCaption')}
          </Typography>
        ) : phase === 'done' ? (
          <>
            <Button variant="outlined" color="inherit" onClick={onBrowseList}>
              {t('backgrounds.import.generate.browseList')}
            </Button>
            <Box sx={{ flex: 1 }} />
            <Button variant="contained" onClick={onClose}>
              {tc('action.close')}
            </Button>
          </>
        ) : phase === 'failed' ? (
          <>
            <Button variant="outlined" color="inherit" onClick={onClose}>
              {tc('action.close')}
            </Button>
            <Box sx={{ flex: 1 }} />
            <Button
              variant="contained"
              onClick={() => {
                setPhase('idle');
                setStep('crs');
              }}
            >
              {t('backgrounds.import.backToStep')}
            </Button>
          </>
        ) : (
          <>
            <Button variant="outlined" color="inherit" onClick={onClose}>
              {tc('action.cancel')}
            </Button>
            <Box sx={{ flex: 1 }} />
            <Button
              variant="outlined"
              color="inherit"
              onClick={() => setStep(steps[Math.max(0, stepIndex - 1)])}
              disabled={stepIndex === 0}
            >
              {t('backgrounds.import.back')}
            </Button>
            {step === 'crs' ? (
              <Button variant="contained" disabled={!canPublish} onClick={() => void publish()}>
                {t('backgrounds.import.start')}
              </Button>
            ) : (
              <Button
                variant="contained"
                disabled={step === 'upload' && !canLeaveUpload}
                onClick={() => setStep(steps[stepIndex + 1])}
              >
                {t('backgrounds.import.next')}
              </Button>
            )}
          </>
        )}
      </Stack>
    </Stack>
  );
}

/** 한 칸 본문 — 스크롤은 본문 안에서만(머리 · 단계 · 푸터는 서 있다). */
function Scroll({ children }: { children: ReactNode }) {
  return <Box sx={{ flex: 1, minHeight: 0, overflow: 'auto', p: 3 }}>{children}</Box>;
}

/** 오른쪽 미리보기 칸 — 매핑 · 좌표계가 같은 자리 · 같은 폭. */
function Aside({ children }: { children: ReactNode }) {
  return (
    <Stack spacing={1.5} sx={{ flex: 'none', width: ASIDE_WIDTH, maxWidth: '40%' }}>
      {children}
    </Stack>
  );
}
