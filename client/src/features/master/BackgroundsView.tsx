import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Button,
  Divider,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { UploadFile as UploadIcon } from '@mui/icons-material';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { useWorldPacks } from '../solution/useWorldPacks';
import { useMapVersions } from './useMapVersions';
import BackgroundImportWizard from './BackgroundImportWizard';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';

type BackgroundMap = components['schemas']['Map'];
type UpsertMap = components['schemas']['UpsertMap'];

interface BackgroundFormValues {
  name: string;
  description: string;
  cad_source_type: string;
  cad_source_filename: string;
}

const EMPTY_FORM: BackgroundFormValues = {
  name: '',
  description: '',
  cad_source_type: '',
  cad_source_filename: '',
};

/**
 * 선택된 배경의 **발행 버전(MapVersion)** 계보 — 임포트가 만들어내는 축
 * (ADR-028). 아래 월드팩 계보와는 다른 층이다: 이건 배경 자체의 발행 단위
 * (원본 + 레이어 매핑 + CRS + 타일)이고, 월드팩은 합성 IR 산출물이다.
 */
function BackgroundMapVersions({ mapId, reloadKey }: { mapId: string; reloadKey: number }) {
  const { t, i18n } = useTranslation('solution');
  const { versions, loading, error, truncated, refresh } = useMapVersions(mapId);
  const [seenKey, setSeenKey] = useState(reloadKey);

  // 발행 직후 부모가 키를 올리면 계보를 다시 읽는다.
  if (reloadKey !== seenKey) {
    setSeenKey(reloadKey);
    refresh();
  }

  if (loading) {
    return (
      <Typography variant="body2" color="text.secondary">
        {t('backgrounds.versions.loading')}
      </Typography>
    );
  }
  if (error) {
    return (
      <Typography variant="body2" color="error">
        {t('backgrounds.versions.error')}
      </Typography>
    );
  }
  if (versions.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('backgrounds.versions.empty')}
      </Typography>
    );
  }

  return (
    <>
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell width={80}>{t('backgrounds.versions.version')}</TableCell>
            <TableCell>{t('backgrounds.versions.hash')}</TableCell>
            <TableCell width={160}>{t('backgrounds.versions.extent')}</TableCell>
            <TableCell width={120}>{t('backgrounds.versions.tiles')}</TableCell>
            <TableCell width={200}>{t('backgrounds.versions.publishedAt')}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {versions.map((version) => (
            <TableRow key={version.id}>
              <TableCell sx={{ fontFamily: 'monospace' }}>v{version.version_no}</TableCell>
              <TableCell sx={{ fontFamily: 'monospace', fontSize: 13 }}>
                {version.content_hash.slice(0, 16)}…
              </TableCell>
              <TableCell>
                {(version.extent.max_x - version.extent.min_x).toFixed(1)} ×{' '}
                {(version.extent.max_y - version.extent.min_y).toFixed(1)} m
              </TableCell>
              <TableCell>
                {t('backgrounds.versions.tileSummary', {
                  count: version.tile_count,
                  maxZoom: version.tile_max_zoom,
                })}
              </TableCell>
              <TableCell>{new Date(version.created_at).toLocaleString(i18n.language)}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {truncated && (
        <Typography variant="caption" color="text.secondary" sx={{ mt: 1, display: 'block' }}>
          {t('backgrounds.lineage.truncated')}
        </Typography>
      )}
    </>
  );
}

/** 선택된 배경의 발행 버전(월드팩) 계보 — 읽기 전용 서브컴포넌트. */
function BackgroundVersionLineage({ mapId }: { mapId: string }) {
  const { t, i18n } = useTranslation('solution');
  const { packs, loading, error, truncated } = useWorldPacks(mapId);

  if (loading) {
    return (
      <Typography variant="body2" color="text.secondary">
        {t('backgrounds.lineage.loading')}
      </Typography>
    );
  }
  if (error) {
    return (
      <Typography variant="body2" color="error">
        {t('backgrounds.lineage.error')}
      </Typography>
    );
  }
  if (packs.length === 0) {
    return (
      <Typography variant="body2" color="text.disabled">
        {t('backgrounds.lineage.empty')}
      </Typography>
    );
  }

  return (
    <>
      <Table size="small">
        <TableHead>
          <TableRow>
            <TableCell>{t('backgrounds.lineage.hash')}</TableCell>
            <TableCell width={200}>{t('backgrounds.lineage.publishedAt')}</TableCell>
          </TableRow>
        </TableHead>
        <TableBody>
          {packs.map((p) => (
            <TableRow key={p.id}>
              <TableCell sx={{ fontFamily: 'monospace', fontSize: 13 }}>
                {p.world_pack_hash.slice(0, 16)}…
              </TableCell>
              <TableCell>{new Date(p.created_at).toLocaleString(i18n.language)}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
      {truncated && (
        <Typography variant="caption" color="text.secondary" sx={{ mt: 1, display: 'block' }}>
          {t('backgrounds.lineage.truncated')}
        </Typography>
      )}
    </>
  );
}

/**
 * 배경(Map) 기준정보 뷰 — Pattern A 단일 마스터 + 버전 계보 (ui_spec §3.1.1,
 * domain_model §3.7 Map, TASK-137 후속 잔여).
 *
 * 배경은 전역 기준정보 마스터(원본 CAD/도면/BIM + 파생 타일 + 좌표계의 버전
 * 계열, ADR-020). 물리 현장 1개 = 배경 1개. 여러 솔루션이 버전@해시로 핀
 * 참조한다. 발행된 버전(월드팩)은 불변이라 하단 계보는 읽기 전용.
 *
 * 명명은 ADR-024: UI 라벨 = "배경", 코드·API = `Map`/`maps`. 전역 `Map` 을
 * 가리지 않도록 클라 타입 별칭만 `BackgroundMap` 을 쓴다.
 *
 * **스코프 = 얇은 카탈로그(Master 결정).** 등록정보 CRUD + 발행 버전/해시 계보만.
 * CAD/도면/BIM 임포트·타일 피라미드 미리보기·오버레이 편집기(OpenLayers, ADR-023)는
 * 명시 이연 — TASK-059(편집기), OQ-UI-001/002.
 */
export default function BackgroundsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<BackgroundMap, UpsertMap>('maps');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedBackground,
    selectedId,
    toggle: toggleSelected,
  } = useMasterDetailSelection(crud.items);

  const [wizardOpen, setWizardOpen] = useState(false);
  // 위저드를 열 때마다 리마운트해 이전 진행 상태가 새 임포트에 남지 않게 한다.
  const [wizardSeq, setWizardSeq] = useState(0);
  const [versionsReloadKey, setVersionsReloadKey] = useState(0);

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('backgrounds.validation.required')),
        description: z.string(),
        cad_source_type: z.string(),
        cad_source_filename: z.string(),
      }),
    [t],
  );

  const form = useForm<BackgroundFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // created_by 는 #101(B2)부터 서버가 토큰에서 유래·불변 관리한다 — 클라가
  // 원본을 되돌려 보내던 보존 우회(#096 originalCreatedBy)는 불필요해져 제거.
  const resetForm = useCallback(
    (data: BackgroundMap | null) => {
      form.reset({
        name: data?.name ?? '',
        description: data?.description ?? '',
        cad_source_type: data?.cad_source_type ?? '',
        cad_source_filename: data?.cad_source_filename ?? '',
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<BackgroundMap, UpsertMap>(crud, resetForm);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('backgrounds.columns.name'), flex: 1, minWidth: 180 },
      {
        field: 'cad_source_type',
        headerName: t('backgrounds.columns.sourceType'),
        width: 150,
        renderCell: (params) =>
          params.value ? (
            params.value
          ) : (
            <Typography variant="caption" color="text.disabled">
              —
            </Typography>
          ),
      },
      {
        field: 'cad_source_filename',
        headerName: t('backgrounds.columns.sourceFile'),
        flex: 1,
        minWidth: 180,
        renderCell: (params) =>
          params.value ? (
            <Typography variant="body2" sx={{ fontFamily: 'monospace' }}>
              {params.value}
            </Typography>
          ) : (
            <Typography variant="caption" color="text.disabled">
              —
            </Typography>
          ),
      },
      { field: 'version', headerName: t('backgrounds.columns.version'), width: 100 },
      {
        field: 'created_at',
        headerName: t('backgrounds.columns.createdAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertMap = {
      name: values.name,
      description: values.description.trim() || null,
      cad_source_type: values.cad_source_type.trim() || null,
      cad_source_filename: values.cad_source_filename.trim() || null,
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2 }}>
      <Alert severity="info" sx={{ mb: 2 }}>
        {t('backgrounds.deferredNotice')}
      </Alert>

      {wizardOpen && (
        <BackgroundImportWizard
          // 열 때마다 새로 시작한다 — 리셋 effect 대신 리마운트(J4 선례).
          key={`import-${wizardSeq}`}
          open
          maps={crud.items}
          initialMapId={selectedId ? String(selectedId) : null}
          onClose={() => setWizardOpen(false)}
          onBrowseList={() => {
            setWizardOpen(false);
            crud.refresh();
          }}
          onPublished={() => {
            // 카탈로그 행(소스 종류·파일명·version)이 발행으로 갱신된다.
            crud.refresh();
            setVersionsReloadKey((key) => key + 1);
          }}
        />
      )}

      <CrudTable
        title={t('backgrounds.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onRowClick={toggleSelected}
        selectedRowId={selectedId}
        toolbarSlot={
          <Stack direction="row" spacing={1} alignItems="center">
            <TextField
              size="small"
              placeholder={t('backgrounds.filterPlaceholder')}
              onChange={(e) => onNameFilterChange(e.target.value.trim())}
            />
            {canWrite && (
              <Button
                size="small"
                variant="outlined"
                startIcon={<UploadIcon />}
                onClick={() => {
                  setWizardSeq((seq) => seq + 1);
                  setWizardOpen(true);
                }}
              >
                {t('backgrounds.import.action')}
              </Button>
            )}
          </Stack>
        }
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      {selectedBackground && (
        <Paper variant="outlined" sx={{ mt: 2, p: 2 }}>
          <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
            {selectedBackground.name}
          </Typography>
          {selectedBackground.description && (
            <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
              {selectedBackground.description}
            </Typography>
          )}
          <Stack direction="row" spacing={3} sx={{ mt: 1, color: 'text.secondary' }}>
            <Typography variant="body2">
              {t('backgrounds.detail.sourceType')}: {selectedBackground.cad_source_type ?? '—'}
            </Typography>
            <Typography variant="body2">
              {t('backgrounds.detail.version')}: {selectedBackground.version}
            </Typography>
          </Stack>

          <Divider sx={{ my: 2 }} />
          <Typography variant="subtitle2" sx={{ mb: 1 }}>
            {t('backgrounds.versions.title')}
          </Typography>
          <BackgroundMapVersions
            key={`versions-${selectedBackground.id}`}
            mapId={selectedBackground.id}
            reloadKey={versionsReloadKey}
          />

          <Divider sx={{ my: 2 }} />
          <Typography variant="subtitle2" sx={{ mb: 1 }}>
            {t('backgrounds.lineage.title')}
          </Typography>
          <BackgroundVersionLineage key={selectedBackground.id} mapId={selectedBackground.id} />
        </Paper>
      )}

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('backgrounds.form.createTitle')}
        editTitle={t('backgrounds.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('backgrounds.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Controller
          name="description"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} label={t('backgrounds.form.description')} multiline minRows={2} />
          )}
        />
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="cad_source_type"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                label={t('backgrounds.form.sourceType')}
                helperText={t('backgrounds.form.sourceTypeHelper')}
                fullWidth
              />
            )}
          />
          <Controller
            name="cad_source_filename"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                label={t('backgrounds.form.sourceFile')}
                fullWidth
                slotProps={{ input: { sx: { fontFamily: 'monospace' } } }}
              />
            )}
          />
        </Box>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
