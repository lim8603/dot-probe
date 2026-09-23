import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormLabel,
  Grid,
  IconButton,
  LinearProgress,
  Menu,
  MenuItem,
  Radio,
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
  Typography,
} from '@mui/material';
import {
  CheckCircle as DoneIcon,
  Close as CloseIcon,
  ErrorOutline as FailedIcon,
  ExpandMore as ExpandMoreIcon,
  InsertDriveFileOutlined as FileIcon,
  RadioButtonUnchecked as WaitingIcon,
  UploadFile as UploadIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { formatFileSize } from './swPackageMeta';
import { awaitMapVersionJob } from './mapVersionJobs';
import { MONO_FONT } from '../../theme/theme';
import { withUnit } from '../../components/master/withUnit';

type ImportAnalysis = components['schemas']['ImportAnalysis'];
type MapVersion = components['schemas']['MapVersion'];
type MapVersionJob = components['schemas']['MapVersionJob'];
type BackgroundMap = components['schemas']['Map'];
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

/** 발행 작업 폴링 간격 — 렌더는 초 단위라 이보다 촘촘할 이유가 없다. */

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
 * 않고 건너뛴다. 대신 도면 미리보기를 좌표계 단계로 옮겨, 축척을 입력하는 동안
 * 무엇을 재는 중인지 보이게 한다.
 */
const RASTER_STEPS = ['upload', 'crs', 'generate'] as const satisfies readonly Step[];

const SEMANTICS: LayerSemantic[] = ['structure', 'drawing', 'excluded'];

/** 시안의 3색 문법 — 벽=primary, 도면=secondary, 제외=중립. */
const SEMANTIC_COLOR: Record<LayerSemantic, 'primary' | 'secondary' | 'default'> = {
  structure: 'primary',
  drawing: 'secondary',
  excluded: 'default',
};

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
          height: 160,
          borderRadius: 1.5,
          border: 1,
          borderColor: 'divider',
          bgcolor: 'action.hover',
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
      <Typography variant="caption" color="text.disabled" align="center">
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

interface CrsForm {
  unitScale: number;
  originX: number;
  originY: number;
  yAxisDown: boolean;
}

interface BackgroundImportWizardProps {
  open: boolean;
  onClose: () => void;
  /** 발행 성공 직후 — 목록/계보 새로고침용. */
  onPublished: (version: MapVersion) => void;
  /** 완료 화면의 "배경 목록에서 보기" — 닫고 방금 발행한 배경을 선택한다. */
  onBrowseList: () => void;
  /** "기존 배경의 새 버전" 셀렉트용 — 뷰가 이미 들고 있는 목록을 넘겨받는다. */
  maps: BackgroundMap[];
  /** 목록에서 선택 중이던 배경이 있으면 v(n+1) 모드로 시작한다. */
  initialMapId?: string | null;
  /**
   * 「+ 추가」 다이얼로그가 배경을 만들고 파일을 스테이징한 채 넘긴 것 — 업로드 단계를
   * 건너뛰고 레이어 매핑(래스터는 좌표계)부터 연다(시안 `MapMasterDetail` #191).
   */
  initialStaged?: { mapId: string; file: File; analysis: ImportAnalysis } | null;
}

/**
 * 배경 임포트 위저드 (ADR-028, TASK-059B 스트림 B · 시안
 * `BackgroundImportWizard` — design_briefs_retired.md#brief-059b §2).
 *
 * 4단계: 파일 업로드 → 레이어 매핑 → 좌표계 → 생성. 임포트는 **기준정보 >
 * 배경** 소관이다(편집기 아님 — 편집기에서 배경은 읽기 전용 바닥면).
 *
 * 서버 계약은 2-스텝이다(ADR-028): 업로드는 스테이징 + 레이어 인벤토리만
 * 돌려주고(행 생성 없음 — 중간에 닫아도 잔여물이 없다), 발행이 재파싱·렌더·
 * 해시를 수행한다. 그래서 이 위저드의 ①~③은 순수 입력 수집이고 실제 부수효과는
 * ④에서 한 번만 일어난다.
 *
 * **진행 표시(#108, ADR-028 §7)**: 발행 요청은 `202` + 작업 리소스를 즉시
 * 돌려주고, 위저드가 그 작업을 폴링한다. 체크리스트는 서버가 보고한 단계
 * (`rendering` → `storing` → `completed`)를 그대로 비추며 경과 시간으로 추정하지
 * 않는다. 입력 오류(422·409·404)는 여전히 요청 자체가 답하므로, 폴링으로 알아내야
 * 하는 실패는 렌더·기록 중에 실제로 터진 것뿐이다.
 */
export default function BackgroundImportWizard({
  open,
  onClose,
  onPublished,
  onBrowseList,
  maps,
  initialMapId,
  initialStaged,
}: BackgroundImportWizardProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');

  const staged = initialStaged ?? null;
  const [step, setStep] = useState<Step>(
    staged ? (staged.analysis.source_format === 'PNG' ? 'crs' : 'mapping') : 'upload',
  );
  const [mode, setMode] = useState<'new' | 'newVersion'>(
    initialMapId || staged ? 'newVersion' : 'new',
  );
  const [newName, setNewName] = useState('');
  const [targetMapId, setTargetMapId] = useState(staged?.mapId ?? initialMapId ?? '');

  const [file, setFile] = useState<File | null>(staged?.file ?? null);
  const [analysis, setAnalysis] = useState<ImportAnalysis | null>(staged?.analysis ?? null);
  const [staging, setStaging] = useState(false);
  const [fileError, setFileError] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);

  const [semantics, setSemantics] = useState<Record<string, LayerSemantic>>(() =>
    staged
      ? Object.fromEntries(staged.analysis.layers.map((layer) => [layer.name, layer.suggested_semantic]))
      : {},
  );
  const [bulkAnchor, setBulkAnchor] = useState<HTMLElement | null>(null);

  const [crs, setCrs] = useState<CrsForm>({
    unitScale: staged?.analysis.detected_unit_scale ?? 1,
    originX: 0,
    originY: 0,
    yAxisDown: false,
  });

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
    async (picked: File | null) => {
      if (!picked) return;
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
        const staged = await apiClient.postForm<ImportAnalysis>('/map-imports', body);
        setAnalysis(staged);
        // 미매핑 기본값은 서버와 같은 값(도면)에서 출발한다 — 벽으로 조용히
        // 승격되는 일이 없어야 한다(ADR-028 §5).
        setSemantics(
          Object.fromEntries(staged.layers.map((layer) => [layer.name, layer.suggested_semantic])),
        );
        setCrs((prev) => ({ ...prev, unitScale: staged.detected_unit_scale ?? prev.unitScale }));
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
   * 예상 extent — 원본 바운딩 박스에 CRS 를 적용한 값.
   *
   * 발행되는 실제 extent 는 **서버가** 제외 레이어를 뺀 기하로 산출한다
   * (ADR-028 §6). 제외 레이어가 도면 가장자리에 있으면 이 미리보기보다 작아질
   * 수 있어, 화면에도 "예상"으로 표기한다.
   */
  const previewExtent = useMemo(() => {
    if (!analysis) return null;
    const bounds = analysis.source_bounds;
    const xs = [bounds.min_x, bounds.max_x].map((x) => x * crs.unitScale + crs.originX);
    const ys = [bounds.min_y, bounds.max_y].map(
      (y) => (crs.yAxisDown ? -y : y) * crs.unitScale + crs.originY,
    );
    return {
      width: Math.abs(xs[1] - xs[0]),
      height: Math.abs(ys[1] - ys[0]),
    };
  }, [analysis, crs]);

  const canLeaveUpload =
    !!analysis && !staging && (mode === 'new' ? newName.trim().length > 0 : !!targetMapId);
  // 벡터는 반입할 기하가 남아 있어야 하고, 래스터는 이미지 자체가 기하다 —
  // 남는 조건은 축척뿐(이미지는 자기 크기를 말해주지 않는다).
  const canPublish = crs.unitScale > 0 && (isRaster || counts.structure + counts.drawing > 0);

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

  /**
   * 작업이 끝날 때까지 폴링하고, 완료되면 발행된 버전을 읽어 온다.
   *
   * 실패는 서버가 작업에 적어 둔 사유를 그대로 올린다 — 렌더 중 터진 일에는
   * 응답할 요청이 남아 있지 않으므로, 그 문장이 유일한 단서다.
   */
  const awaitJob = (mapId: string, job: MapVersionJob): Promise<MapVersion> =>
    awaitMapVersionJob(mapId, job, {
      onStatus: setJobStatus,
      isAlive: () => alive.current,
      failedText: t('backgrounds.import.generate.failedTitle'),
    });

  const publish = async () => {
    if (!analysis) return;
    setStep('generate');
    setPhase('running');
    setFailure(null);
    setJobStatus(null);
    try {
      let mapId = targetMapId;
      if (mode === 'new') {
        const created = await apiClient.post<BackgroundMap>('/maps', {
          name: newName.trim(),
          cad_source_type: null,
          cad_source_filename: null,
        });
        mapId = created.id;
        setTargetMapId(created.id);
      }
      const job = await apiClient.post<MapVersionJob>(`/maps/${mapId}/versions`, {
        import_id: analysis.import_id,
        source_filename: analysis.source_filename,
        layer_mapping: Object.entries(semantics).map(([layer, semantic]) => ({ layer, semantic })),
        crs: {
          unit_scale: crs.unitScale,
          origin_x: crs.originX,
          origin_y: crs.originY,
          y_axis_down: crs.yAxisDown,
        },
      });
      setJobStatus(job.status);
      const version = await awaitJob(mapId, job);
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
   * (실패면 실패), 뒤는 대기.
   *
   * 작업이 생기기 전에 실패하면(`jobStatus === null`) 첫 항목에 실패를 세운다 —
   * 그 국면에서 깨질 수 있는 것은 파싱·매핑·중복 판정뿐이다.
   */
  const taskState = (index: number): 'done' | 'active' | 'failed' | 'waiting' => {
    if (phase === 'done') return 'done';
    const stage = jobStatus ? (STAGE_INDEX[jobStatus] ?? 0) : 0;
    if (index < stage) return 'done';
    if (index > stage) return 'waiting';
    if (phase === 'failed') return 'failed';
    return phase === 'running' ? 'active' : 'waiting';
  };

  const targetLabel =
    mode === 'new'
      ? newName.trim() || t('backgrounds.import.target.newPlaceholder')
      : t('backgrounds.import.target.nextVersion', {
          name: maps.find((m) => m.id === targetMapId)?.name ?? '',
        });

  return (
    <Dialog open={open} onClose={phase === 'running' ? undefined : onClose} maxWidth="lg" fullWidth>
      <DialogTitle sx={{ pb: 1 }}>
        <Stack direction="row" alignItems="center" spacing={1.5}>
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography variant="h6">{t('backgrounds.import.title')}</Typography>
            <Typography variant="caption" color="text.secondary">
              {targetLabel}
            </Typography>
          </Box>
          <IconButton
            aria-label={tc('action.close')}
            onClick={onClose}
            disabled={phase === 'running'}
          >
            <CloseIcon />
          </IconButton>
        </Stack>
      </DialogTitle>

      <DialogContent dividers>
        <Stepper activeStep={stepIndex} sx={{ mb: 3 }}>
          {steps.map((name) => (
            <Step key={name}>
              <StepLabel>{t(`backgrounds.import.steps.${name}`)}</StepLabel>
            </Step>
          ))}
        </Stepper>

        {step === 'upload' && (
          <Stack spacing={2.5}>
            <Box>
              <FormLabel sx={{ fontSize: 13, fontWeight: 600 }}>
                {t('backgrounds.import.upload.mode')}
              </FormLabel>
              {/* 시안 문법: 라디오 "카드" 2장, 선택된 카드 안에서 입력이 이어진다. */}
              <Grid container spacing={1.5} sx={{ mt: 0.5 }}>
                {(['new', 'newVersion'] as const).map((option) => {
                  const active = mode === option;
                  const disabled = option === 'newVersion' && maps.length === 0;
                  return (
                    <Grid size={{ xs: 12, sm: 6 }} key={option}>
                      <Box
                        onClick={() => !disabled && setMode(option)}
                        sx={{
                          display: 'flex',
                          alignItems: 'flex-start',
                          gap: 1.25,
                          p: 1.75,
                          height: '100%',
                          borderRadius: 1.5,
                          border: 1.5,
                          borderColor: active ? 'primary.main' : 'divider',
                          bgcolor: active ? 'action.selected' : 'background.paper',
                          cursor: disabled ? 'not-allowed' : 'pointer',
                          opacity: disabled ? 0.5 : 1,
                        }}
                      >
                        <Radio
                          size="small"
                          checked={active}
                          disabled={disabled}
                          sx={{ p: 0, mt: 0.25 }}
                          inputProps={{
                            'aria-label': t(
                              option === 'new'
                                ? 'backgrounds.import.upload.modeNew'
                                : 'backgrounds.import.upload.modeVersion',
                            ),
                          }}
                        />
                        <Box sx={{ flex: 1, minWidth: 0 }}>
                          <Typography variant="body2" fontWeight={600} sx={{ mb: 0.75 }}>
                            {t(
                              option === 'new'
                                ? 'backgrounds.import.upload.modeNew'
                                : 'backgrounds.import.upload.modeVersion',
                            )}
                          </Typography>
                          {active &&
                            (option === 'new' ? (
                              <TextField
                                size="small"
                                fullWidth
                                label={t('backgrounds.import.upload.newName')}
                                placeholder={t('backgrounds.import.upload.newNamePlaceholder')}
                                value={newName}
                                onChange={(e) => setNewName(e.target.value)}
                              />
                            ) : (
                              <TextField
                                select
                                size="small"
                                fullWidth
                                label={t('backgrounds.import.upload.targetMap')}
                                value={targetMapId}
                                onChange={(e) => setTargetMapId(e.target.value)}
                              >
                                {maps.map((map) => (
                                  <MenuItem key={map.id} value={map.id}>
                                    {map.name}
                                  </MenuItem>
                                ))}
                              </TextField>
                            ))}
                        </Box>
                      </Box>
                    </Grid>
                  );
                })}
              </Grid>
            </Box>

            {/* 포맷은 고르는 것이 아니라 올린 파일이 정한다 — 서버가 바이트로
                판별하므로(확장자 아님) 여기 값은 그 결과를 비출 뿐이다. */}
            <TextField
              select
              size="small"
              label={t('backgrounds.import.upload.format')}
              value={analysis?.source_format ?? 'DXF'}
              sx={{ maxWidth: 260 }}
              helperText={t('backgrounds.import.upload.formatHelp')}
            >
              <MenuItem value="DXF">DXF</MenuItem>
              <MenuItem value="PNG">PNG</MenuItem>
              <MenuItem value="PDF" disabled>
                PDF ({t('backgrounds.import.upload.laterFormat')})
              </MenuItem>
            </TextField>

            <input
              ref={fileInput}
              type="file"
              accept=".dxf,.png"
              hidden
              onChange={(e) => {
                void pickFile(e.target.files?.[0] ?? null);
                e.target.value = '';
              }}
            />
            {analysis && file ? (
              <Stack
                direction="row"
                spacing={1.5}
                alignItems="center"
                sx={{ p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1 }}
              >
                <FileIcon color="primary" />
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Typography variant="body2" fontWeight={600} sx={{ wordBreak: 'break-all' }}>
                    {analysis.source_filename}
                  </Typography>
                  <Stack direction="row" spacing={0.75} sx={{ mt: 0.75 }} flexWrap="wrap">
                    <Chip size="small" label={formatFileSize(analysis.source_size_bytes)} />
                    <Chip
                      size="small"
                      label={
                        analysis.detected_unit_scale
                          ? t('backgrounds.import.upload.detectedUnit', {
                              scale: analysis.detected_unit_scale,
                            })
                          : t('backgrounds.import.upload.unitlessDrawing')
                      }
                    />
                    <Chip
                      size="small"
                      label={t('backgrounds.import.upload.layerCount', {
                        count: analysis.layers.length,
                      })}
                    />
                  </Stack>
                </Box>
                <Button size="small" onClick={() => fileInput.current?.click()}>
                  {t('backgrounds.import.upload.replace')}
                </Button>
              </Stack>
            ) : (
              <Box
                onClick={() => fileInput.current?.click()}
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => {
                  e.preventDefault();
                  void pickFile(e.dataTransfer.files?.[0] ?? null);
                }}
                sx={{
                  p: 4,
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  gap: 0.5,
                  border: 2,
                  borderStyle: 'dashed',
                  borderColor: fileError ? 'error.main' : 'divider',
                  borderRadius: 1,
                  cursor: 'pointer',
                  bgcolor: 'action.hover',
                }}
              >
                <UploadIcon color="action" />
                <Typography variant="body2" fontWeight={600}>
                  {t('backgrounds.import.upload.dropTitle')}
                </Typography>
                <Typography variant="caption" color="text.disabled">
                  {t('backgrounds.import.upload.dropSub')}
                </Typography>
              </Box>
            )}
            {staging && <LinearProgress />}
            {fileError && <Alert severity="error">{fileError}</Alert>}
          </Stack>
        )}

        {step === 'mapping' && analysis && (
          <Stack spacing={2}>
            <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap">
              {SEMANTICS.map((semantic) => (
                <Chip
                  key={semantic}
                  size="small"
                  variant={semantic === 'excluded' ? 'filled' : 'outlined'}
                  color={SEMANTIC_COLOR[semantic]}
                  label={`${t(`backgrounds.import.semantics.${semantic}`)} ${counts[semantic]}`}
                />
              ))}
              <Box sx={{ flex: 1 }} />
              {/* 시안은 단일 버튼("나머지 모두 도면으로")이지만, 나머지 두 구분도
                  같은 규칙으로 필요해 메뉴로 열어 둔다. 기본 항목이 도면이다. */}
              <Button
                size="small"
                variant="outlined"
                endIcon={<ExpandMoreIcon />}
                onClick={(e) => setBulkAnchor(e.currentTarget)}
              >
                {t('backgrounds.import.mapping.bulkTo', {
                  semantic: t('backgrounds.import.semantics.drawing'),
                })}
              </Button>
              <Menu anchorEl={bulkAnchor} open={!!bulkAnchor} onClose={() => setBulkAnchor(null)}>
                {(['drawing', 'structure', 'excluded'] as LayerSemantic[]).map((semantic) => (
                  <MenuItem key={semantic} onClick={() => applyBulk(semantic)}>
                    {t('backgrounds.import.mapping.bulkTo', {
                      semantic: t(`backgrounds.import.semantics.${semantic}`),
                    })}
                  </MenuItem>
                ))}
              </Menu>
            </Stack>

            <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1.5, overflow: 'hidden' }}>
              <Table size="small">
                <TableHead>
                  <TableRow sx={{ '& th': { bgcolor: 'action.hover' } }}>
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
                        <TableCell sx={{ fontSize: 12.5 }}>
                          {layer.name}
                        </TableCell>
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
                            size="small"
                            fullWidth
                            value={semantic}
                            onChange={(e) =>
                              setSemantics((prev) => ({
                                ...prev,
                                [layer.name]: e.target.value as LayerSemantic,
                              }))
                            }
                            slotProps={{
                              htmlInput: {
                                'aria-label': `${layer.name} ${t('backgrounds.import.mapping.semantic')}`,
                              },
                            }}
                            sx={{
                              '& .MuiSelect-select': {
                                fontWeight: 600,
                                color:
                                  semantic === 'excluded'
                                    ? 'text.disabled'
                                    : `${SEMANTIC_COLOR[semantic]}.main`,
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

            <Grid container spacing={2}>
              <Grid size={{ xs: 12, md: 8 }}>
                <DrawingPreview importId={analysis.import_id} caption={t('backgrounds.import.mapping.preview')} />
              </Grid>
              <Grid size={{ xs: 12, md: 4 }}>
                <Box
                  sx={{
                    height: '100%',
                    p: 1.5,
                    borderRadius: 1.5,
                    border: 1,
                    borderColor: 'divider',
                    display: 'flex',
                    flexDirection: 'column',
                    justifyContent: 'center',
                    gap: 1,
                  }}
                >
                  <Typography variant="caption" color="text.secondary">
                    {t('backgrounds.import.mapping.previewScope')}
                  </Typography>
                  <Typography variant="caption" color="text.secondary">
                    {t('backgrounds.import.mapping.unmappedDefault')}
                  </Typography>
                  <Typography variant="caption" color="text.secondary">
                    {t('backgrounds.import.mapping.bulkScope')}
                  </Typography>
                </Box>
              </Grid>
            </Grid>
          </Stack>
        )}

        {step === 'crs' && (
          <Stack spacing={2}>
            {isRaster && analysis && (
              <>
                {/* 래스터는 매핑 단계를 건너뛰므로 미리보기가 여기 온다 — 축척을
                    입력하는 동안 무엇을 재는 중인지 보여야 한다. */}
                <Alert severity="info">{t('backgrounds.import.crs.rasterNotice')}</Alert>
                <DrawingPreview
                  importId={analysis.import_id}
                  caption={t('backgrounds.import.mapping.preview')}
                />
              </>
            )}
            <Grid container spacing={2}>
              <Grid size={{ xs: 12, sm: 4 }}>
                <TextField
                  select
                  fullWidth
                  label={t('backgrounds.import.crs.unitPreset')}
                  value={
                    UNIT_PRESETS.find((preset) => preset.scale === crs.unitScale)?.key ?? 'custom'
                  }
                  onChange={(e) => {
                    const preset = UNIT_PRESETS.find((p) => p.key === e.target.value);
                    if (preset) setCrs((prev) => ({ ...prev, unitScale: preset.scale }));
                  }}
                >
                  {UNIT_PRESETS.map((preset) => (
                    <MenuItem key={preset.key} value={preset.key}>
                      {t(`backgrounds.import.crs.units.${preset.key}`)}
                    </MenuItem>
                  ))}
                  <MenuItem value="custom" disabled>
                    {t('backgrounds.import.crs.custom')}
                  </MenuItem>
                </TextField>
              </Grid>
              <Grid size={{ xs: 12, sm: 4 }}>
                <TextField
                  fullWidth
                  type="number"
                  label={t('backgrounds.import.crs.unitScale')}
                  value={crs.unitScale}
                  onChange={(e) =>
                    setCrs((prev) => ({ ...prev, unitScale: Number(e.target.value) }))
                  }
                  error={!(crs.unitScale > 0)}
                  helperText={t('backgrounds.import.crs.unitScaleHelp')}
                />
              </Grid>
              <Grid size={{ xs: 12, sm: 4 }}>
                <Typography variant="caption" fontWeight={600} color="text.secondary">
                  {t('backgrounds.import.crs.yAxis')}
                </Typography>
                <ToggleButtonGroup
                  exclusive
                  size="small"
                  value={crs.yAxisDown ? 'down' : 'up'}
                  onChange={(_, value: 'up' | 'down' | null) => {
                    if (value) setCrs((prev) => ({ ...prev, yAxisDown: value === 'down' }));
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
              </Grid>
              <Grid size={{ xs: 12, sm: 6 }}>
                <TextField
                  fullWidth
                  type="number"
                  {...withUnit(t('backgrounds.import.crs.originX'))}
                  value={crs.originX}
                  onChange={(e) => setCrs((prev) => ({ ...prev, originX: Number(e.target.value) }))}
                />
              </Grid>
              <Grid size={{ xs: 12, sm: 6 }}>
                <TextField
                  fullWidth
                  type="number"
                  {...withUnit(t('backgrounds.import.crs.originY'))}
                  value={crs.originY}
                  onChange={(e) => setCrs((prev) => ({ ...prev, originY: Number(e.target.value) }))}
                />
              </Grid>
            </Grid>

            {previewExtent && (
              <Stack spacing={0.75}>
                <Stack
                  direction="row"
                  alignItems="center"
                  justifyContent="space-between"
                  sx={{
                    p: 1.5,
                    border: 1,
                    borderColor: 'divider',
                    borderRadius: 1.5,
                    bgcolor: 'action.hover',
                  }}
                >
                  <Typography variant="caption" fontWeight={600} color="text.disabled">
                    {t('backgrounds.import.crs.extentPreview')}
                  </Typography>
                  <Typography variant="subtitle1" fontWeight={700} sx={{ fontVariantNumeric: 'tabular-nums' }}>
                    {t('backgrounds.import.crs.extentValue', {
                      width: previewExtent.width.toFixed(1),
                      height: previewExtent.height.toFixed(1),
                    })}
                  </Typography>
                </Stack>
                <Typography variant="caption" color="text.disabled">
                  {t('backgrounds.import.crs.extentPreviewNote')}
                </Typography>
              </Stack>
            )}
            <Typography variant="caption" color="text.disabled">
              {t('backgrounds.import.crs.fixedNotice')}
            </Typography>
          </Stack>
        )}

        {step === 'generate' && (
          <Stack spacing={2}>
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
                <Grid container spacing={1.5}>
                  {([
                    {
                      key: 'extent',
                      value: t('backgrounds.import.crs.extentValue', {
                        width: (published.extent.max_x - published.extent.min_x).toFixed(1),
                        height: (published.extent.max_y - published.extent.min_y).toFixed(1),
                      }),
                    },
                    {
                      key: 'tileLevels',
                      value: `z0 – z${published.tile_max_zoom}`,
                    },
                    {
                      key: 'tileCount',
                      value: t('backgrounds.import.generate.tileCountValue', {
                        count: published.tile_count,
                      }),
                    },
                    // `as const` — 없으면 key 가 string 으로 넓어져 아래 i18n
                    // 템플릿 키가 타입 검사를 통과하지 못한다.
                  ] as const
                  ).map((item) => (
                    <Grid size={{ xs: 12, sm: 4 }} key={item.key}>
                      <Box
                        sx={{
                          p: 1.5,
                          borderRadius: 1.5,
                          border: 1,
                          borderColor: 'divider',
                          bgcolor: 'action.hover',
                        }}
                      >
                        <Typography variant="caption" fontWeight={600} color="text.disabled">
                          {t(`backgrounds.import.generate.result.${item.key}`)}
                        </Typography>
                        <Typography variant="subtitle1" fontWeight={700}>
                          {item.value}
                        </Typography>
                      </Box>
                    </Grid>
                  ))}
                </Grid>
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

            <Stack spacing={1} sx={{ borderTop: 1, borderColor: 'divider', pt: 1 }}>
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
                    <Typography
                      variant="body2"
                      color={state === 'waiting' ? 'text.disabled' : 'text.primary'}
                    >
                      {t(`backgrounds.import.generate.tasks.${task}`)}
                    </Typography>
                  </Stack>
                );
              })}
            </Stack>
            {phase === 'running' && (
              <>
                <LinearProgress />
                <Typography variant="caption" color="text.disabled" align="center">
                  {t('backgrounds.import.generate.runningCaption')}
                </Typography>
              </>
            )}
          </Stack>
        )}
      </DialogContent>

      {/* 시안 문법: 진행 중에는 푸터가 통째로 비어 취소할 수 없음을 드러낸다. */}
      {phase !== 'running' && (
        <DialogActions sx={{ px: 3, py: 2 }}>
          {phase === 'done' ? (
            <>
              <Button onClick={onBrowseList}>{t('backgrounds.import.generate.browseList')}</Button>
              <Box sx={{ flex: 1 }} />
              <Button variant="contained" onClick={onClose}>
                {tc('action.close')}
              </Button>
            </>
          ) : phase === 'failed' ? (
            <>
              <Button onClick={onClose}>{tc('action.close')}</Button>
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
              <Button onClick={onClose}>{tc('action.cancel')}</Button>
              <Box sx={{ flex: 1 }} />
              <Button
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
        </DialogActions>
      )}
    </Dialog>
  );
}
