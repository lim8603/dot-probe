import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Autocomplete, Box, Chip, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { asStringArray, mergeCapabilities, useCapabilityOptions } from './capabilityList';
import { normalizeChips } from '../../components/chips';
import { type components } from '../../api/types';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';

type EquipmentType = components['schemas']['EquipmentType'];
type Equipment = components['schemas']['Equipment'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

interface InstanceFormValues {
  name: string;
  /** 조직 라벨 — **개체에만** 붙는다(타입은 벤더 카탈로그, ADR-030). */
  organization_id: string;
  /** 선언 능력 — 카탈로그 제안 + `x-` 벤더 확장 (ADR-038, 판정은 (로봇×설비) 쌍). */
  capabilities: string[];
  /** 이 한 대에만 해당하는 값 (자유 JSON, 선택). 공유 제원은 타입이 든다. */
  propertiesJson: string;
}

const EMPTY_FORM: InstanceFormValues = {
  name: '',
  organization_id: '',
  capabilities: [],
  propertiesJson: '{}',
};

/**
 * 설비 개체(설치 유닛) 하위 목록 — 선택된 타입으로 등록된 개체만 보인다
 * (`type_id` 필터). Pattern B 의 인스턴스 tier (ADR-062 ②).
 *
 * 부모(EquipmentsView)가 `key={type.id}` 로 렌더하므로 타입을 바꾸면 이 패널이
 * 재마운트되고 `useCrudResource` 의 초기 필터가 새 type_id 로 고정된다.
 *
 * 개체는 **여기서만 만든다** — 레이아웃 편집기는 등록된 개체를 골라 놓기만
 * 한다(Master #182 "기준정보는 AppShell, 편집기는 배치"). 어느 도면에 놓였는지
 * (설치 위치)는 S3 에서 이 표에 온다.
 */
export default function EquipmentInstancePanel({
  type,
  canWrite,
}: {
  type: EquipmentType;
  canWrite: boolean;
}) {
  const { t, i18n } = useTranslation('solution');
  const crud = useCrudResource<Equipment, UpsertEquipment>('equipments', {
    filters: { type_id: type.id },
  });
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const capabilityOptions = useCapabilityOptions('equipment');

  // 폼이 편집하지 못하는 비문자열 능력 항목은 저장 시 원본을 보존한다(058D 리뷰).
  const [originalCapabilities, setOriginalCapabilities] = useState<unknown>(null);

  const formSchema = useMemo(
    () =>
      z
        .object({
          name: z.string().trim().min(1, t('equipments.validation.nameRequired')),
          organization_id: z.string(),
          capabilities: z.array(z.string()),
          propertiesJson: z.string(),
        })
        .superRefine((values, ctx) => {
          const raw = values.propertiesJson;
          if (!raw.trim()) return;
          let ok = false;
          try {
            const parsed: unknown = JSON.parse(raw);
            ok = typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed);
          } catch {
            ok = false;
          }
          if (!ok) {
            ctx.addIssue({
              code: 'custom',
              path: ['propertiesJson'],
              message: t('equipments.validation.propertiesJson'),
            });
          }
        }),
    [t],
  );
  const form = useForm<InstanceFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: Equipment | null) => {
      const props =
        data?.properties && typeof data.properties === 'object' && !Array.isArray(data.properties)
          ? data.properties
          : {};
      setOriginalCapabilities(data?.capabilities ?? null);
      form.reset({
        name: data?.name ?? '',
        organization_id: data?.organization_id ?? '',
        capabilities: asStringArray(data?.capabilities),
        propertiesJson: JSON.stringify(props, null, 2),
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<Equipment, UpsertEquipment>(crud, resetForm);

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('equipments.instances.columns.name'), flex: 1, minWidth: 160 },
      {
        field: 'organization_id',
        headerName: t('equipments.instances.columns.organization'),
        width: 150,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
      {
        field: 'capabilities',
        headerName: t('equipments.instances.columns.capabilities'),
        width: 150,
        sortable: false,
        renderCell: (params) => {
          const caps = asStringArray(params.value);
          if (caps.length === 0) {
            return (
              <Typography variant="caption" color="text.disabled">
                —
              </Typography>
            );
          }
          return (
            <Stack direction="row" spacing={0.5} sx={{ flexWrap: 'nowrap', overflow: 'hidden' }}>
              {caps.slice(0, 2).map((c) => (
                <Chip key={c} label={c} size="small" />
              ))}
              {caps.length > 2 && <Chip label={`+${caps.length - 2}`} size="small" variant="outlined" />}
            </Stack>
          );
        },
      },
      {
        field: 'created_at',
        headerName: t('equipments.instances.columns.registeredAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language, orgLabel],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertEquipment = {
      name: values.name,
      type_id: type.id,
      properties: values.propertiesJson.trim()
        ? (JSON.parse(values.propertiesJson) as Record<string, unknown>)
        : {},
      capabilities: mergeCapabilities(originalCapabilities, values.capabilities),
      organization_id: values.organization_id || null,
    };
    await edit.submit(body);
  });

  return (
    <Box>
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
          {t('equipments.instances.title')}
        </Typography>
        <Chip
          size="small"
          label={crud.total}
          color="primary"
          variant="outlined"
          sx={{ height: 20, fontSize: 11.5, fontWeight: 700 }}
        />
      </Stack>
      <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.5 }}>
        {t('equipments.instances.caption')}
      </Typography>
      <CrudTable
        columns={columns}
        rows={crud.items}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('equipments.instances.form.createTitle', { type: type.name })}
        editTitle={t('equipments.instances.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('equipments.instances.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('equipments.instances.form.nameHelp')}
              autoFocus
            />
          )}
        />
        <Controller
          name="organization_id"
          control={form.control}
          render={({ field }) => (
            <OrganizationSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
            />
          )}
        />
        <Controller
          name="capabilities"
          control={form.control}
          render={({ field }) => (
            <Autocomplete
              multiple
              // freeSolo 는 유지 — 카탈로그 밖 벤더 능력(`x-`)을 막지 않는다.
              freeSolo
              options={capabilityOptions}
              value={field.value}
              onChange={(_, value) => field.onChange(normalizeChips(value))}
              renderTags={(value, getTagProps) =>
                value.map((option, index) => (
                  <Chip label={option} size="small" {...getTagProps({ index })} key={option} />
                ))
              }
              renderInput={(params) => (
                <TextField
                  {...params}
                  label={t('equipments.instances.form.capabilities')}
                  helperText={t('equipments.instances.form.capabilitiesHelp')}
                />
              )}
            />
          )}
        />
        <Controller
          name="propertiesJson"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('equipments.instances.form.propertiesJson')}
              multiline
              minRows={3}
              error={!!fieldState.error}
              helperText={
                fieldState.error?.message ?? t('equipments.instances.form.propertiesJsonHelp')
              }
              slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 13 } } }}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
