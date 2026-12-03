import { useEffect, useRef, useState } from 'react';
import { Box, LinearProgress, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import FilePickField from '../../components/master/FilePickField';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { formatFileSize } from './swPackageMeta';
import { awaitMapVersionJob } from './mapVersionJobs';
import { withUnit } from '../../components/master/withUnit';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';

type BackgroundMap = components['schemas']['Map'];
type ImportAnalysis = components['schemas']['ImportAnalysis'];
type MapVersionJob = components['schemas']['MapVersionJob'];

/** Just under the server's 64 MiB `MAX_UPLOAD_BYTES`, leaving room for the multipart headers. */
const MAX_FILE_BYTES = 64 * 1024 * 1024 - 64 * 1024;
const POSITIVE_RE = /^\d+(\.\d+)?$/;

/** One size field: label plus unit cell, right-aligned. The accessible name stays "Width (m)". */
function sizeLabel(label: string, unit: string) {
  return withUnit(`${label} (${unit})`, { htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal' } });
}

export interface StagedBackground {
  map: BackgroundMap;
  file: File;
  analysis: ImportAnalysis;
}

/**
 * "+ Add" dialog for backgrounds; it also covers file import.
 *
 * One file field decides the source. A picked file is staged here and fills the size from the
 * analysis, read-only; "Next" creates the background record and the import wizard continues with
 * layer mapping, coordinate system and publishing. With no file (or one taken out with its X) the
 * background is blank: the user types W x H in metres and "Add" creates the background plus an
 * empty v1 frame. The description belongs to the background itself, not to a version (ADR-065).
 *
 * Origin and scale are not asked here: a blank background is a frame at origin (0, 0) in metre
 * units, and calibration is the background editor's job.
 */
export default function BackgroundAddDialog({
  open,
  onClose,
  onStaged,
  onBlankCreated,
}: {
  open: boolean;
  onClose: () => void;
  /** File source: the background is created and the staged file handed on to the wizard. */
  onStaged: (staged: StagedBackground) => void;
  /** Blank source: called once the background and its v1 exist. */
  onBlankCreated: (map: BackgroundMap) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();

  const [name, setName] = useState('');
  const [organizationId, setOrganizationId] = useState('');
  const [description, setDescription] = useState('');
  const [width, setWidth] = useState('');
  const [height, setHeight] = useState('');
  const [file, setFile] = useState<File | null>(null);
  // A file picked (even while its analysis is under way) makes this an import; none, a blank background.
  const source: 'file' | 'blank' = file ? 'file' : 'blank';
  // An analysis is kept with the file it was asked for and counts only while that file is the one
  // picked, so a late answer can never stand for another file.
  const [analyzed, setAnalyzed] = useState<{ file: File; analysis: ImportAnalysis } | null>(null);
  const analysis = analyzed && analyzed.file === file ? analyzed.analysis : null;
  const [staging, setStaging] = useState(false);
  // Every pick and every removal moves this on; an answer to an older request is dropped.
  const request = useRef(0);
  const [fileError, setFileError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [submitted, setSubmitted] = useState(false);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  const pickFile = async (picked: File) => {
    if (picked.size > MAX_FILE_BYTES) {
      setFileError(t('backgrounds.import.errors.tooLarge'));
      return;
    }
    const at = ++request.current;
    const current = () => alive.current && at === request.current;
    setFileError(null);
    setFile(picked);
    setStaging(true);
    try {
      const body = new FormData();
      body.set('file', picked);
      const answer = await apiClient.postForm<ImportAnalysis>('/map-imports', body);
      if (current()) setAnalyzed({ file: picked, analysis: answer });
    } catch (error) {
      if (!current()) return;
      setFile(null);
      setAnalyzed(null);
      setFileError(error instanceof Error ? error.message : String(error));
    } finally {
      if (current()) setStaging(false);
    }
  };

  const clearFile = () => {
    request.current += 1;
    setFile(null);
    setAnalyzed(null);
    setFileError(null);
    setStaging(false);
  };

  // Size comes from the analysis and is read-only: drawing bounding box times the detected unit (source units when none).
  const analyzedSize = analysis
    ? (() => {
        const scale = analysis.detected_unit_scale ?? 1;
        const b = analysis.source_bounds;
        return {
          width: ((b.max_x - b.min_x) * scale).toFixed(1),
          height: ((b.max_y - b.min_y) * scale).toFixed(1),
          unit: analysis.detected_unit_scale ? 'm' : t('backgrounds.add.sourceUnits'),
        };
      })()
    : null;

  const nameMissing = !name.trim();
  const widthBad = !POSITIVE_RE.test(width.trim()) || Number(width) <= 0;
  const heightBad = !POSITIVE_RE.test(height.trim()) || Number(height) <= 0;
  const canSubmit =
    !nameMissing && (source === 'file' ? !!analysis && !!file && !staging : !widthBad && !heightBad);

  const createMap = () =>
    apiClient.post<BackgroundMap>('/maps', {
      name: name.trim(),
      description: description.trim() || null,
      cad_source_type: null,
      cad_source_filename: null,
      organization_id: organizationId || null,
    });

  const onSubmit = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setSubmitted(true);
    if (!canSubmit) return;
    setBusy(true);
    try {
      const map = await createMap();
      if (source === 'file' && file && analysis) {
        onStaged({ map, file, analysis });
        return;
      }
      const job = await apiClient.post<MapVersionJob>(`/maps/${map.id}/versions/blank`, {
        width_m: Number(width),
        height_m: Number(height),
      });
      await awaitMapVersionJob(map.id, job, {
        isAlive: () => alive.current,
        failedText: t('backgrounds.import.generate.failedTitle'),
      });
      if (!alive.current) return;
      dispatch(notificationEnqueued(t('backgrounds.add.blankDone'), 'success'));
      onBlankCreated(map);
    } catch (error) {
      if (!alive.current) return;
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      if (alive.current) setBusy(false);
    }
  };

  return (
    <FormDialogFrame
      open={open}
      title={t('backgrounds.form.createTitle')}
      onSubmit={(e) => void onSubmit(e)}
      onClose={onClose}
      busy={busy}
      submitLabel={source === 'file' ? t('backgrounds.import.next') : tc('action.add')}
      submitDisabled={!canSubmit}
      footerCaption={source === 'file' ? t('backgrounds.add.fileFoot') : t('backgrounds.add.blankFoot')}
    >
      <TextField
        label={t('backgrounds.form.name')}
        value={name}
        onChange={(e) => setName(e.target.value)}
        required
        autoFocus
        error={submitted && nameMissing}
        helperText={submitted && nameMissing ? t('backgrounds.validation.required') : undefined}
        placeholder={t('backgrounds.add.namePlaceholder')}
      />
      <OrganizationSelect
        organizations={orgs.organizations}
        value={organizationId}
        onChange={(value) => setOrganizationId(value ?? '')}
      />
      <TextField
        label={t('backgrounds.form.description')}
        value={description}
        onChange={(e) => setDescription(e.target.value)}
        placeholder={t('backgrounds.form.descriptionPlaceholder')}
      />

      <Stack spacing={1}>
        <FilePickField
          label={t('backgrounds.add.file')}
          accept=".dxf,.png"
          // The file shows from the pick, so its X also cancels an analysis still under way.
          file={file}
          fileName={analysis?.source_filename ?? file?.name}
          testId="background-file-input"
          error={fileError}
          onPick={(picked) => void pickFile(picked)}
          onClear={clearFile}
          facts={
            analysis && [
              analysis.source_format,
              formatFileSize(analysis.source_size_bytes),
              t('backgrounds.import.upload.layerCount', { count: analysis.layers.length }),
            ]
          }
        />
        {staging && <LinearProgress />}
        {source === 'file' ? (
          // Size is set by the file (corrections belong to the wizard's coordinate-system step); same two fields as a blank background.
          <Stack spacing={0.5}>
            <Box sx={{ display: 'flex', gap: 1.5 }}>
              <TextField
                {...sizeLabel(t('backgrounds.add.width'), analyzedSize?.unit ?? 'm')}
                value={analyzedSize?.width ?? ''}
                disabled
                fullWidth
              />
              <TextField
                {...sizeLabel(t('backgrounds.add.height'), analyzedSize?.unit ?? 'm')}
                value={analyzedSize?.height ?? ''}
                disabled
                fullWidth
              />
            </Box>
            {analyzedSize && (
              <Typography variant="caption" color="text.secondary">
                {t('backgrounds.add.sizeLocked')}
              </Typography>
            )}
          </Stack>
        ) : (
          <Box sx={{ display: 'flex', gap: 1.5 }}>
            <TextField
              {...sizeLabel(t('backgrounds.add.width'), 'm')}
              value={width}
              onChange={(e) => setWidth(e.target.value)}
              required
              fullWidth
              error={submitted && widthBad}
              helperText={submitted && widthBad ? t('backgrounds.add.validation.positive') : undefined}
            />
            <TextField
              {...sizeLabel(t('backgrounds.add.height'), 'm')}
              value={height}
              onChange={(e) => setHeight(e.target.value)}
              required
              fullWidth
              error={submitted && heightBad}
              helperText={submitted && heightBad ? t('backgrounds.add.validation.positive') : undefined}
            />
          </Box>
        )}
      </Stack>
    </FormDialogFrame>
  );
}
