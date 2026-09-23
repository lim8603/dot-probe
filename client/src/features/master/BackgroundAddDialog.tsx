import { useEffect, useRef, useState } from 'react';
import { Box, Chip, LinearProgress, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import FilePickField from '../../components/master/FilePickField';
import SourceChoice from '../../components/master/SourceChoice';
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

/** 서버 `MAX_UPLOAD_BYTES`(64 MiB)보다 살짝 아래 — multipart 헤더 몫. */
const MAX_FILE_BYTES = 64 * 1024 * 1024 - 64 * 1024;
const POSITIVE_RE = /^\d+(\.\d+)?$/;

/** 크기 칸 한 벌 — 라벨 + 단위 셀 · 오른쪽 정렬(규칙 25 · 36). 접근성 이름은 「폭 (m)」 원문. */
function sizeLabel(label: string, unit: string) {
  return withUnit(`${label} (${unit})`, { htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal' } });
}

export interface StagedBackground {
  map: BackgroundMap;
  file: File;
  analysis: ImportAnalysis;
}

/**
 * 「+ 추가」 다이얼로그 — 임포트를 흡수했다(디자인 2차 A · 시안 `MapMasterDetail` #191).
 *
 * 첫 칸 「원본」 = **파일 | 빈 배경**. 파일이면 여기서 스테이징해 크기를 **분석값으로
 * 채워 잠그고**, 「다음」이 배경 레코드를 만든 뒤 위저드의 레이어 매핑 · 좌표계 · 발행으로
 * 이어진다. 빈 배경이면 W×H(m)를 손으로 적고 「추가」가 배경 + 빈 v1(프레임)을 만든다.
 * 「배경 설명」은 배경 자체의 속성이다(`maps.description` · 버전과 무관 · ADR-065 Amendment 1).
 *
 * 원점 · 스케일은 여기서 받지 않는다 — 빈 배경은 원점 (0, 0) · 1 m 단위 프레임이고, 보정은
 * 배경 에디터(TASK-175)의 몫이다.
 */
export default function BackgroundAddDialog({
  open,
  onClose,
  onStaged,
  onBlankCreated,
}: {
  open: boolean;
  onClose: () => void;
  /** 파일 원본 — 배경을 만들고 스테이징 결과를 넘긴다(위저드가 이어받는다). */
  onStaged: (staged: StagedBackground) => void;
  /** 빈 배경 — 배경 + v1 이 만들어진 뒤. */
  onBlankCreated: (map: BackgroundMap) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();

  const [source, setSource] = useState<'file' | 'blank'>('file');
  const [name, setName] = useState('');
  const [organizationId, setOrganizationId] = useState('');
  const [description, setDescription] = useState('');
  const [width, setWidth] = useState('');
  const [height, setHeight] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [analysis, setAnalysis] = useState<ImportAnalysis | null>(null);
  const [staging, setStaging] = useState(false);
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
    setFileError(null);
    setFile(picked);
    setStaging(true);
    try {
      const body = new FormData();
      body.set('file', picked);
      setAnalysis(await apiClient.postForm<ImportAnalysis>('/map-imports', body));
    } catch (error) {
      setFile(null);
      setAnalysis(null);
      setFileError(error instanceof Error ? error.message : String(error));
    } finally {
      setStaging(false);
    }
  };

  // 크기 = 분석값 · 잠김(시안): 도면 바운딩 박스 × 감지 단위(없으면 원본 단위 그대로).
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
      {/* 원본 — 파일 | 빈 배경. 고른 쪽만 아래 칸이 바뀐다. */}
      <SourceChoice
        label={t('backgrounds.add.source')}
        value={source}
        onChange={setSource}
        options={[
          {
            key: 'file',
            label: t('backgrounds.add.sourceFile'),
            help: t('backgrounds.add.sourceFileHelp'),
          },
          {
            key: 'blank',
            label: t('backgrounds.add.sourceBlank'),
            help: t('backgrounds.add.sourceBlankHelp'),
          },
        ]}
      />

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
        helperText={t('backgrounds.form.descriptionHelp')}
      />

      {source === 'file' ? (
        <Stack spacing={1}>
          <FilePickField
            label={t('backgrounds.add.file')}
            required
            accept=".dxf,.png"
            file={analysis ? file : null}
            fileName={analysis?.source_filename}
            testId="background-file-input"
            error={fileError}
            onPick={(picked) => void pickFile(picked)}
            summary={
              analysis && (
                <>
                  <Chip label={analysis.source_format} />
                  <Chip label={formatFileSize(analysis.source_size_bytes)} />
                  <Chip
                    label={t('backgrounds.import.upload.layerCount', { count: analysis.layers.length })}
                  />
                </>
              )
            }
          />
          {staging && <LinearProgress />}
          {/* 크기 = 분석값 · 잠김 — 파일이 정한다(사람이 고치는 것은 위저드의 좌표계 단계). 빈 배경과 같은 두 칸이다(규칙 25). */}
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
    </FormDialogFrame>
  );
}
