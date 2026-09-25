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
 * Generate-step checklist, one item per stage the server reports (ADR-028).
 *
 * `convert` (parsing, mapping resolution, hashing) finishes inside the request, so it is done as
 * soon as the job exists. The other two mirror the job's `rendering` and `storing` status; nothing
 * is estimated from elapsed time.
 */
const GENERATE_TASKS = ['convert', 'tiles', 'store'] as const;

/** Job status to the index of the checklist item in progress. */
const STAGE_INDEX: Record<string, number> = {
  rendering: 1,
  storing: 2,
  completed: GENERATE_TASKS.length,
};

/** Server `MAX_UPLOAD_BYTES` (64 MiB) minus room for multipart overhead, so a file at the limit does not hit 413. */
const MAX_FILE_BYTES = 64 * 1024 * 1024 - 64 * 1024;

const STEPS = ['upload', 'mapping', 'crs', 'generate'] as const;
type Step = (typeof STEPS)[number];
/** Steps when "+ Add" already staged the file: no upload step. */
const STAGED_STEPS = ['mapping', 'crs', 'generate'] as const satisfies readonly Step[];
const STAGED_RASTER_STEPS = ['crs', 'generate'] as const satisfies readonly Step[];

/**
 * Raster (PNG) imports skip layer mapping: a single image has no layers to classify (the
 * server accepts only an empty `layer_mapping`), so the step would have nothing to do. The drawing
 * preview also shows on the coordinate-system step.
 */
const RASTER_STEPS = ['upload', 'crs', 'generate'] as const satisfies readonly Step[];

const SEMANTICS: LayerSemantic[] = ['structure', 'drawing', 'excluded'];

/** Three-color scheme: structure = primary, drawing = secondary, excluded = neutral. */
const SEMANTIC_COLOR: Record<LayerSemantic, 'primary' | 'secondary' | 'default'> = {
  structure: 'primary',
  drawing: 'secondary',
  excluded: 'default',
};

/** Width of the preview column on the right; mapping and coordinate-system steps show the same image in the same place. */
const ASIDE_WIDTH = 400;

/**
 * Overview image of the staged drawing. It is the z0 tile from the same rasterizer publishing
 * uses, so what the user sees while mapping is the real drawing, not a placeholder.
 *
 * Like tiles, it sits behind authentication and cannot load through `<img src>`; it is fetched as a
 * blob, handed over as an object URL and revoked on unmount.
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
        /* The preview is optional; a failure does not block mapping. */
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
              // Inverted in the dark theme, as the map tiles are.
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

/** Unit presets offered when the DXF has no `$INSUNITS`. */
const UNIT_PRESETS = [
  { key: 'mm', scale: 0.001 },
  { key: 'cm', scale: 0.01 },
  { key: 'm', scale: 1 },
  { key: 'inch', scale: 0.0254 },
  { key: 'ft', scale: 0.3048 },
] as const;

/** Coordinate-system fields hold text while typing, so entering "0." or "-" is not wiped. */
interface CrsForm {
  /** "Custom" was chosen; the field stays even when the typed value matches a preset. */
  custom: boolean;
  unitScale: string;
  originX: string;
  originY: string;
  yAxisDown: boolean;
}

function crsFrom(source: ImportAnalysis | null): CrsForm {
  return {
    // An image has no unit, so the scale (metres per pixel) is always typed by the user.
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
  /** Background that receives the new version. The wizard only adds versions; new backgrounds come from "+ Add". */
  mapId: string;
  mapName: string;
  /** Version number the publish creates, shown in the header strip. */
  nextVersionNo: number;
  onClose: () => void;
  /** Called right after a successful publish so the list and lineage refresh. */
  onPublished: (version: MapVersion) => void;
  /** "View in background list" on the done screen: closes and selects the background just published. */
  onBrowseList: () => void;
  /**
   * File already staged by the "+ Add" dialog after it created the background. The upload step is
   * skipped and the wizard opens at layer mapping (coordinate system for rasters).
   */
  initialStaged?: { file: File; analysis: ImportAnalysis } | null;
}

/**
 * Background import wizard. See ADR-028.
 *
 * A full-page screen that replaces the background page: the header strip (close, target), steps
 * and footer stay put and only the body changes, so the height does not jump between steps and the
 * layer table scrolls inside the body. Same header strip as the background editor.
 *
 * Steps: upload, layer mapping, coordinate system, generate (upload is skipped when the file comes
 * staged, mapping for rasters). The server contract has two calls: upload returns the staging and
 * layer inventory without creating rows, and publish re-parses, renders and hashes. The earlier
 * steps only collect input; side effects happen once, in the generate step.
 *
 * Progress: publish answers `202` with a job resource right away and the wizard polls it. The
 * checklist mirrors the stage the server reports.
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
  /** Last job stage reported by the server; the checklist's only source. */
  const [jobStatus, setJobStatus] = useState<string | null>(null);
  /** Stops polling after unmount. */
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
        // Start from the server's suggestion, which leaves unrecognized layers as drawing, so nothing is
        // silently promoted to structure (ADR-028).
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
   * Site extent preview: the source bounding box with the coordinate system applied.
   *
   * The published extent is computed by the server from the geometry minus excluded layers
   * (ADR-028), so it can be smaller when an excluded layer sits at the edge (the tooltip says so).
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
  // A vector import needs some geometry left to bring in; for a raster the image itself is the
  // geometry, so only the scale remains (an image does not know its own size).
  const crsValid = unitScale !== null && unitScale > 0 && originX !== null && originY !== null;
  const canPublish = crsValid && (isRaster || counts.structure + counts.drawing > 0);

  const applyBulk = (semantic: LayerSemantic) => {
    setBulkAnchor(null);
    // "The rest" means layers still at their suggested semantic; mappings the user already changed
    // are not silently overwritten.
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
      // Failures surface the reason the server stored on the job; a render that fails has no request left to answer.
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
   * State of one checklist item: items before the server stage are done, the stage item is
   * active (or failed), later items wait. A failure before the job exists marks the first item failed.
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
      {/* Header strip, as in the editor: close, title, target. Closing is disabled while generating. */}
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
              {/* The format is not chosen: the server detects it from the bytes and the chip on the file row shows the result. */}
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
                {/*
                 * The mockup has a single "all remaining to drawing" button; the other two semantics need the
                 * same rule, so it opens a menu. The tooltip says what "remaining" means.
                 */}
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

              {/* The layer table scrolls inside the body under a sticky header. */}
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
                            {/* DXF layer color, to tell related layers apart by eye. */}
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
            {/* Inputs up to 640 px wide; the preview sits on the right, as on the mapping step. */}
            <Stack spacing={2} sx={{ flex: 1, minWidth: 0, '& > *': { maxWidth: 640 } }}>
              {isRaster && <Alert severity="info">{t('backgrounds.import.crs.rasterNotice')}</Alert>}
              <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 2, alignItems: 'start' }}>
                {/* Unit: one combo plus a "custom" escape; the number field appears only when custom is chosen. */}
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
                  {/* The tooltip explains why this is a preview (the server re-measures without excluded layers). */}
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
                        // `as const` keeps `key` a literal union; widened to string, the i18n template key would fail type checking.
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

      {/* Footer, always present at a fixed height. While generating it shows one line instead of buttons: closing is not possible. */}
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

/** Step body; only the body scrolls (header, steps and footer stay put). */
function Scroll({ children }: { children: ReactNode }) {
  return <Box sx={{ flex: 1, minHeight: 0, overflow: 'auto', p: 3 }}>{children}</Box>;
}

/** Preview column on the right, same place and width on the mapping and coordinate-system steps. */
function Aside({ children }: { children: ReactNode }) {
  return (
    <Stack spacing={1.5} sx={{ flex: 'none', width: ASIDE_WIDTH, maxWidth: '40%' }}>
      {children}
    </Stack>
  );
}
