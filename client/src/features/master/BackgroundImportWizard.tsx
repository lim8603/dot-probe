import { useCallback, useMemo, useRef, useState } from 'react';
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
  Divider,
  FormControl,
  FormControlLabel,
  FormLabel,
  Grid,
  IconButton,
  LinearProgress,
  Menu,
  MenuItem,
  Radio,
  RadioGroup,
  Stack,
  Step,
  StepLabel,
  Stepper,
  Switch,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import {
  CheckCircle as DoneIcon,
  Close as CloseIcon,
  ErrorOutline as FailedIcon,
  InsertDriveFileOutlined as FileIcon,
  RadioButtonUnchecked as WaitingIcon,
  UploadFile as UploadIcon,
} from '@mui/icons-material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { formatFileSize } from './swPackageMeta';

type ImportAnalysis = components['schemas']['ImportAnalysis'];
type MapVersion = components['schemas']['MapVersion'];
type BackgroundMap = components['schemas']['Map'];
type LayerSemantic = components['schemas']['LayerSemantic'];

/** 서버 `MAX_UPLOAD_BYTES` (64 MiB) — multipart 오버헤드 몫을 빼 경계 413 을 피한다. */
const MAX_FILE_BYTES = 64 * 1024 * 1024 - 64 * 1024;

const STEPS = ['upload', 'mapping', 'crs', 'generate'] as const;
type Step = (typeof STEPS)[number];

const SEMANTICS: LayerSemantic[] = ['structure', 'drawing', 'excluded'];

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
  /** "기존 배경의 새 버전" 셀렉트용 — 뷰가 이미 들고 있는 목록을 넘겨받는다. */
  maps: BackgroundMap[];
  /** 목록에서 선택 중이던 배경이 있으면 v(n+1) 모드로 시작한다. */
  initialMapId?: string | null;
}

/**
 * 배경 임포트 위저드 (ADR-028, TASK-059B 스트림 B · 시안
 * `BackgroundImportWizard` — design_brief_059B_import.md §2).
 *
 * 4단계: 파일 업로드 → 레이어 매핑 → 좌표계 → 생성. 임포트는 **기준정보 >
 * 배경** 소관이다(편집기 아님 — 편집기에서 배경은 읽기 전용 바닥면).
 *
 * 서버 계약은 2-스텝이다(ADR-028): 업로드는 스테이징 + 레이어 인벤토리만
 * 돌려주고(행 생성 없음 — 중간에 닫아도 잔여물이 없다), 발행이 재파싱·렌더·
 * 해시를 수행한다. 그래서 이 위저드의 ①~③은 순수 입력 수집이고 실제 부수효과는
 * ④에서 한 번만 일어난다.
 *
 * **진행 표시의 한계(트레이서 #107)**: 발행은 동기 요청 하나다. 체크리스트 3항목은
 * 서버가 보고하는 단계별 진척이 아니라 그 요청의 상태를 함께 반영한다 — 비동기
 * 발행 + 진행 조회 리소스는 후속(ADR-028 Consequences).
 */
export default function BackgroundImportWizard({
  open,
  onClose,
  onPublished,
  maps,
  initialMapId,
}: BackgroundImportWizardProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');

  const [step, setStep] = useState<Step>('upload');
  const [mode, setMode] = useState<'new' | 'newVersion'>(initialMapId ? 'newVersion' : 'new');
  const [newName, setNewName] = useState('');
  const [targetMapId, setTargetMapId] = useState(initialMapId ?? '');

  const [file, setFile] = useState<File | null>(null);
  const [analysis, setAnalysis] = useState<ImportAnalysis | null>(null);
  const [staging, setStaging] = useState(false);
  const [fileError, setFileError] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);

  const [semantics, setSemantics] = useState<Record<string, LayerSemantic>>({});
  const [bulkAnchor, setBulkAnchor] = useState<HTMLElement | null>(null);

  const [crs, setCrs] = useState<CrsForm>({
    unitScale: 1,
    originX: 0,
    originY: 0,
    yAxisDown: false,
  });

  const [phase, setPhase] = useState<'idle' | 'running' | 'done' | 'failed'>('idle');
  const [published, setPublished] = useState<MapVersion | null>(null);
  const [failure, setFailure] = useState<string | null>(null);

  const stepIndex = STEPS.indexOf(step);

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
  const canPublish = counts.structure + counts.drawing > 0 && crs.unitScale > 0;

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
    if (!analysis) return;
    setStep('generate');
    setPhase('running');
    setFailure(null);
    try {
      let mapId = targetMapId;
      if (mode === 'new') {
        const created = await apiClient.post<BackgroundMap>('/maps', {
          name: newName.trim(),
          description: null,
          cad_source_type: null,
          cad_source_filename: null,
        });
        mapId = created.id;
        setTargetMapId(created.id);
      }
      const version = await apiClient.post<MapVersion>(`/maps/${mapId}/versions`, {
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
      setPublished(version);
      setPhase('done');
      onPublished(version);
    } catch (error) {
      setFailure(error instanceof Error ? error.message : String(error));
      setPhase('failed');
    }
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
          {STEPS.map((name) => (
            <Step key={name}>
              <StepLabel>{t(`backgrounds.import.steps.${name}`)}</StepLabel>
            </Step>
          ))}
        </Stepper>

        {step === 'upload' && (
          <Stack spacing={2}>
            <FormControl>
              <FormLabel>{t('backgrounds.import.upload.mode')}</FormLabel>
              <RadioGroup
                row
                value={mode}
                onChange={(e) => setMode(e.target.value as 'new' | 'newVersion')}
              >
                <FormControlLabel
                  value="new"
                  control={<Radio />}
                  label={t('backgrounds.import.upload.modeNew')}
                />
                <FormControlLabel
                  value="newVersion"
                  control={<Radio />}
                  disabled={maps.length === 0}
                  label={t('backgrounds.import.upload.modeVersion')}
                />
              </RadioGroup>
            </FormControl>

            {mode === 'new' ? (
              <TextField
                label={t('backgrounds.import.upload.newName')}
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                required
                fullWidth
              />
            ) : (
              <TextField
                select
                label={t('backgrounds.import.upload.targetMap')}
                value={targetMapId}
                onChange={(e) => setTargetMapId(e.target.value)}
                required
                fullWidth
              >
                {maps.map((map) => (
                  <MenuItem key={map.id} value={map.id}>
                    {map.name}
                  </MenuItem>
                ))}
              </TextField>
            )}

            <TextField
              select
              label={t('backgrounds.import.upload.format')}
              value="DXF"
              fullWidth
              helperText={t('backgrounds.import.upload.formatHelp')}
            >
              <MenuItem value="DXF">DXF</MenuItem>
              <MenuItem value="PDF" disabled>
                PDF ({t('backgrounds.import.upload.laterFormat')})
              </MenuItem>
              <MenuItem value="PNG" disabled>
                PNG ({t('backgrounds.import.upload.laterFormat')})
              </MenuItem>
            </TextField>

            <input
              ref={fileInput}
              type="file"
              accept=".dxf"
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
                  <Typography variant="caption" color="text.secondary">
                    {formatFileSize(analysis.source_size_bytes)} ·{' '}
                    {t('backgrounds.import.upload.layerCount', { count: analysis.layers.length })} ·{' '}
                    {analysis.detected_unit_scale
                      ? t('backgrounds.import.upload.detectedUnit', {
                          scale: analysis.detected_unit_scale,
                        })
                      : t('backgrounds.import.upload.unitlessDrawing')}
                  </Typography>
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
                  color={semantic === 'structure' ? 'primary' : 'default'}
                  label={`${t(`backgrounds.import.semantics.${semantic}`)} ${counts[semantic]}`}
                />
              ))}
              <Box sx={{ flex: 1 }} />
              <Button size="small" onClick={(e) => setBulkAnchor(e.currentTarget)}>
                {t('backgrounds.import.mapping.bulk')}
              </Button>
              <Menu
                anchorEl={bulkAnchor}
                open={!!bulkAnchor}
                onClose={() => setBulkAnchor(null)}
              >
                {SEMANTICS.map((semantic) => (
                  <MenuItem key={semantic} onClick={() => applyBulk(semantic)}>
                    {t('backgrounds.import.mapping.bulkTo', {
                      semantic: t(`backgrounds.import.semantics.${semantic}`),
                    })}
                  </MenuItem>
                ))}
              </Menu>
            </Stack>
            <Typography variant="caption" color="text.secondary">
              {t('backgrounds.import.mapping.bulkScope')}
            </Typography>

            <Table size="small">
              <TableHead>
                <TableRow>
                  <TableCell>{t('backgrounds.import.mapping.layer')}</TableCell>
                  <TableCell width={120} align="right">
                    {t('backgrounds.import.mapping.entities')}
                  </TableCell>
                  <TableCell width={220}>{t('backgrounds.import.mapping.semantic')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {analysis.layers.map((layer) => (
                  <TableRow key={layer.name}>
                    <TableCell sx={{ fontFamily: 'monospace' }}>{layer.name}</TableCell>
                    <TableCell align="right">{layer.entity_count}</TableCell>
                    <TableCell>
                      <TextField
                        select
                        size="small"
                        fullWidth
                        value={semantics[layer.name] ?? 'drawing'}
                        onChange={(e) =>
                          setSemantics((prev) => ({
                            ...prev,
                            [layer.name]: e.target.value as LayerSemantic,
                          }))
                        }
                        slotProps={{
                          htmlInput: { 'aria-label': `${layer.name} ${t('backgrounds.import.mapping.semantic')}` },
                        }}
                      >
                        {SEMANTICS.map((semantic) => (
                          <MenuItem key={semantic} value={semantic}>
                            {t(`backgrounds.import.semantics.${semantic}`)}
                          </MenuItem>
                        ))}
                      </TextField>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </Stack>
        )}

        {step === 'crs' && (
          <Stack spacing={2}>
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
                <FormControlLabel
                  control={
                    <Switch
                      checked={crs.yAxisDown}
                      onChange={(e) => setCrs((prev) => ({ ...prev, yAxisDown: e.target.checked }))}
                    />
                  }
                  label={t('backgrounds.import.crs.yAxisDown')}
                />
              </Grid>
              <Grid size={{ xs: 12, sm: 6 }}>
                <TextField
                  fullWidth
                  type="number"
                  label={t('backgrounds.import.crs.originX')}
                  value={crs.originX}
                  onChange={(e) => setCrs((prev) => ({ ...prev, originX: Number(e.target.value) }))}
                />
              </Grid>
              <Grid size={{ xs: 12, sm: 6 }}>
                <TextField
                  fullWidth
                  type="number"
                  label={t('backgrounds.import.crs.originY')}
                  value={crs.originY}
                  onChange={(e) => setCrs((prev) => ({ ...prev, originY: Number(e.target.value) }))}
                />
              </Grid>
            </Grid>

            {previewExtent && (
              <Box sx={{ p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1 }}>
                <Typography variant="caption" color="text.secondary">
                  {t('backgrounds.import.crs.extentPreview')}
                </Typography>
                <Typography variant="h6">
                  {previewExtent.width.toFixed(1)} m × {previewExtent.height.toFixed(1)} m
                </Typography>
                <Typography variant="caption" color="text.disabled">
                  {t('backgrounds.import.crs.extentPreviewNote')}
                </Typography>
              </Box>
            )}
            <Alert severity="info">{t('backgrounds.import.crs.fixedNotice')}</Alert>
          </Stack>
        )}

        {step === 'generate' && (
          <Stack spacing={2}>
            {phase === 'running' && <LinearProgress />}
            <Stack spacing={1}>
              {['convert', 'tiles', 'hash'].map((task) => (
                <Stack key={task} direction="row" spacing={1.5} alignItems="center">
                  {phase === 'done' ? (
                    <DoneIcon color="success" fontSize="small" />
                  ) : phase === 'failed' ? (
                    <FailedIcon color="error" fontSize="small" />
                  ) : phase === 'running' ? (
                    <CircularProgress size={16} />
                  ) : (
                    <WaitingIcon color="disabled" fontSize="small" />
                  )}
                  <Typography variant="body2">
                    {t(`backgrounds.import.generate.tasks.${task}`)}
                  </Typography>
                </Stack>
              ))}
            </Stack>
            <Typography variant="caption" color="text.disabled">
              {t('backgrounds.import.generate.syncNote')}
            </Typography>

            {phase === 'done' && published && (
              <>
                <Divider />
                <Alert severity="success">{t('backgrounds.import.generate.doneTitle')}</Alert>
                <Box sx={{ p: 1.5, border: 1, borderColor: 'divider', borderRadius: 1 }}>
                  <Typography variant="subtitle2" sx={{ fontFamily: 'monospace' }}>
                    v{published.version_no} @{published.content_hash.slice(0, 8)}
                  </Typography>
                  <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
                    {t('backgrounds.import.generate.extent', {
                      width: (published.extent.max_x - published.extent.min_x).toFixed(1),
                      height: (published.extent.max_y - published.extent.min_y).toFixed(1),
                    })}
                  </Typography>
                  <Typography variant="body2" color="text.secondary">
                    {t('backgrounds.import.generate.tiles', {
                      count: published.tile_count,
                      maxZoom: published.tile_max_zoom,
                    })}
                  </Typography>
                </Box>
              </>
            )}
            {phase === 'failed' && (
              <Alert severity="error">
                <Typography variant="body2" fontWeight={600}>
                  {t('backgrounds.import.generate.failedTitle')}
                </Typography>
                <Typography variant="caption" component="div">
                  {failure}
                </Typography>
              </Alert>
            )}
          </Stack>
        )}
      </DialogContent>

      <DialogActions sx={{ px: 3, py: 2 }}>
        <Button onClick={onClose} disabled={phase === 'running'}>
          {phase === 'done' ? tc('action.close') : tc('action.cancel')}
        </Button>
        <Box sx={{ flex: 1 }} />
        {step !== 'upload' && phase !== 'done' && (
          <Button
            onClick={() => setStep(STEPS[Math.max(0, stepIndex - 1)])}
            disabled={phase === 'running'}
          >
            {t('backgrounds.import.back')}
          </Button>
        )}
        {step === 'upload' && (
          <Button variant="contained" disabled={!canLeaveUpload} onClick={() => setStep('mapping')}>
            {t('backgrounds.import.next')}
          </Button>
        )}
        {step === 'mapping' && (
          <Button variant="contained" onClick={() => setStep('crs')}>
            {t('backgrounds.import.next')}
          </Button>
        )}
        {step === 'crs' && (
          <Button variant="contained" disabled={!canPublish} onClick={() => void publish()}>
            {t('backgrounds.import.start')}
          </Button>
        )}
      </DialogActions>
    </Dialog>
  );
}
