import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Chip,
  Divider,
  FormControlLabel,
  Paper,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import PayloadInstancePanel from './PayloadInstancePanel';
import { SPEC_NUMBER_RE } from '../../components/CrudForm/schemaSpec';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';

type Payload = components['schemas']['Payload'];
type UpsertPayload = components['schemas']['UpsertPayload'];

interface PayloadFormValues {
  name: string;
  weight_kg: string;
  volume_m3: string;
  material: string;
  handling_notes: string;
  instance_tracking: boolean;
}

const EMPTY_FORM: PayloadFormValues = {
  name: '',
  weight_kg: '',
  volume_m3: '',
  material: '',
  handling_notes: '',
  instance_tracking: false,
};

/** 선택 입력 숫자 문자열 → number | null. */
function optionalNumber(raw: string): number | null {
  const s = raw.trim();
  return s ? Number(s) : null;
}

/**
 * 페이로드 기준정보 뷰 — Pattern B 레퍼런스+인스턴스 2-tier (ui_spec §3.1.1).
 *
 * 상단 = 타입(규격) 목록. 행 선택 시 하단에 규격 요약 + 개체(인스턴스) 하위
 * 목록이 열린다. 개체 추적은 `instance_tracking = true` 타입에서만 의미가 있어
 * (`payload_instances` 주석), 꺼진 타입은 안내만 표시한다.
 *
 * 사용 이력(usage_count·마지막 위치·마지막 로봇)은 런타임 값이므로 기준정보에
 * 인라인하지 않고 개체의 "운영" 딥링크로만 연결한다(§11.3).
 */
export default function PayloadsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Payload, UpsertPayload>('payloads');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedPayload,
    selectedId,
    toggle: toggleSelected,
  } = useMasterDetailSelection(crud.items);

  const formSchema = useMemo(
    () =>
      z
        .object({
          name: z.string().trim().min(1, t('payloads.validation.required')),
          weight_kg: z.string(),
          volume_m3: z.string(),
          material: z.string(),
          handling_notes: z.string(),
          instance_tracking: z.boolean(),
        })
        .superRefine((values, ctx) => {
          for (const key of ['weight_kg', 'volume_m3'] as const) {
            const s = values[key].trim();
            if (s && !SPEC_NUMBER_RE.test(s)) {
              ctx.addIssue({ code: 'custom', path: [key], message: t('payloads.validation.number') });
            }
          }
        }),
    [t],
  );

  const form = useForm<PayloadFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // 편집 진입 시점의 추적 설정 — 켜져 있던 것을 끄면 기존 개체가 목록에서
  // 사라지므로(삭제는 아님) 경고를 띄우는 기준이 된다(058D 리뷰).
  const [originalTracking, setOriginalTracking] = useState(false);

  const resetForm = useCallback(
    (data: Payload | null) => {
      setOriginalTracking(data?.instance_tracking ?? false);
      form.reset({
        name: data?.name ?? '',
        weight_kg: data?.weight_kg != null ? String(data.weight_kg) : '',
        volume_m3: data?.volume_m3 != null ? String(data.volume_m3) : '',
        material: data?.material ?? '',
        handling_notes: data?.handling_notes ?? '',
        instance_tracking: data?.instance_tracking ?? false,
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<Payload, UpsertPayload>(crud, resetForm);

  const trackingNow = useWatch({ control: form.control, name: 'instance_tracking' });
  const trackingTurnedOff = edit.dialog === 'edit' && originalTracking && !trackingNow;

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('payloads.columns.name'), flex: 1, minWidth: 160 },
      {
        field: 'weight_kg',
        headerName: t('payloads.columns.weight'),
        width: 110,
        valueFormatter: (value: number | null) => (value != null ? `${value} kg` : '—'),
      },
      { field: 'material', headerName: t('payloads.columns.material'), width: 130 },
      {
        field: 'instance_tracking',
        headerName: t('payloads.columns.tracking'),
        width: 130,
        renderCell: (params) =>
          params.value ? (
            <Chip label={t('payloads.tracking.on')} size="small" color="primary" variant="outlined" />
          ) : (
            <Typography variant="caption" color="text.disabled">
              {t('payloads.tracking.off')}
            </Typography>
          ),
      },
      {
        field: 'created_at',
        headerName: t('payloads.columns.createdAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertPayload = {
      name: values.name,
      weight_kg: optionalNumber(values.weight_kg),
      volume_m3: optionalNumber(values.volume_m3),
      material: values.material.trim() || null,
      handling_notes: values.handling_notes.trim() || null,
      instance_tracking: values.instance_tracking,
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('payloads.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onRowClick={toggleSelected}
        selectedRowId={selectedId}
        toolbarSlot={
          <TextField
            size="small"
            placeholder={t('payloads.filterPlaceholder')}
            onChange={(e) => onNameFilterChange(e.target.value.trim())}
          />
        }
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      {selectedPayload && (
        <Paper variant="outlined" sx={{ mt: 2, p: 2 }}>
          <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
            {selectedPayload.name}
          </Typography>
          <Stack direction="row" spacing={3} sx={{ mt: 0.5, color: 'text.secondary' }}>
            {selectedPayload.weight_kg != null && (
              <Typography variant="body2">
                {t('payloads.detail.weight')}: {selectedPayload.weight_kg} kg
              </Typography>
            )}
            {selectedPayload.volume_m3 != null && (
              <Typography variant="body2">
                {t('payloads.detail.volume')}: {selectedPayload.volume_m3} m³
              </Typography>
            )}
            {selectedPayload.material && (
              <Typography variant="body2">
                {t('payloads.detail.material')}: {selectedPayload.material}
              </Typography>
            )}
          </Stack>
          {selectedPayload.handling_notes && (
            <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
              {selectedPayload.handling_notes}
            </Typography>
          )}

          <Divider sx={{ my: 2 }} />
          {selectedPayload.instance_tracking ? (
            <PayloadInstancePanel
              key={selectedPayload.id}
              payload={selectedPayload}
              canWrite={canWrite}
            />
          ) : (
            <Alert severity="info" icon={false} sx={{ py: 0.5 }}>
              <Typography variant="caption">{t('payloads.instances.notTracked')}</Typography>
            </Alert>
          )}
        </Paper>
      )}

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={
          edit.dialog === 'edit' ? t('payloads.form.editTitle') : t('payloads.form.createTitle')
        }
        onSubmit={(e) => void onSubmit(e)}
        onClose={edit.closeDialog}
        saving={edit.saving}
        conflict={edit.conflict}
        onReload={() => void edit.reloadConflicted()}
        footerCaption={
          edit.dialog === 'edit' && edit.editing
            ? t('payloads.form.lastEdited', {
                when: new Date(edit.editing.updatedAt).toLocaleString(i18n.language),
              })
            : undefined
        }
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('payloads.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="weight_kg"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('payloads.form.weight')}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          <Controller
            name="volume_m3"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('payloads.form.volume')}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
        </Box>
        <Controller
          name="material"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} label={t('payloads.form.material')} />
          )}
        />
        <Controller
          name="handling_notes"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} label={t('payloads.form.handlingNotes')} multiline minRows={2} />
          )}
        />
        <Controller
          name="instance_tracking"
          control={form.control}
          render={({ field }) => (
            <FormControlLabel
              control={<Switch checked={field.value} onChange={(e) => field.onChange(e.target.checked)} />}
              label={t('payloads.form.instanceTracking')}
            />
          )}
        />
        {/* 추적을 끄면 등록된 개체가 화면에서 사라진다(서버에는 남는다) — 무언의
            고아화가 되지 않도록 저장 전에 알린다(058D 리뷰). */}
        {trackingTurnedOff && (
          <Alert severity="warning" icon={false} sx={{ py: 0.5 }}>
            <Typography variant="caption">{t('payloads.form.trackingOffWarning')}</Typography>
          </Alert>
        )}
      </CrudFormDialog>

      <ConfirmDeleteDialog
        open={edit.deleting !== null}
        targetName={edit.deleting?.row.name ?? ''}
        onConfirm={() => void edit.confirmDelete()}
        onClose={edit.closeDelete}
        deleting={edit.removing}
      />
    </Box>
  );
}
