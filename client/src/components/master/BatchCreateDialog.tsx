import { useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, Link, Stack, TextField, Typography } from '@mui/material';
import { Trans, useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';
import FormDialogFrame from '../CrudForm/FormDialogFrame';
import { apiClient } from '../../api/client';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { OrganizationSelect } from '../../features/master/OrganizationField';
import { useOrganizations } from '../../features/master/useOrganizations';

/** 서버 `MAX_BATCH` 와 같은 상한 — 넘기면 서버도 422 다. */
const MAX_BATCH = 500;
const PREVIEW_HEAD = 3;

interface Values {
  serial_prefix: string;
  start_no: string;
  count: string;
  organization_id: string;
}

/**
 * 시리얼 접두어 + 시작 번호 + 수량으로 개체를 한 번에 만드는 다이얼로그
 * (디자인 2차 A ③ · TASK-176 · 서버 `POST /{resource}/batch`, 전부 아니면 전무).
 *
 * 로봇 · 설비 · 운반물 개체가 같은 조각을 쓴다 — 다른 것은 자원 경로와 소유
 * 타입의 키 이름(`payload_id` · `model_id` · `type_id`)뿐이다. 시작 번호를
 * `0001` 처럼 적으면 그 자릿수를 서버에 `digits` 로 넘겨 0 채움을 지킨다.
 */
export default function BatchCreateDialog({
  open,
  onClose,
  onCreated,
  resource,
  ownerKey,
  ownerId,
  ownerName,
  defaultPrefix,
  noun = 'serial',
}: {
  open: boolean;
  onClose: () => void;
  /** 생성 뒤(목록 새로고침은 호출자 몫). */
  onCreated: (count: number) => void;
  /** `payload-instances` · `robot-instances` · `equipments`. */
  resource: string;
  /** 서버 본문의 소유 타입 키 — `payload_id` · `model_id` · `type_id`. */
  ownerKey: string;
  ownerId: string;
  /** 다이얼로그 부제(어느 타입의 개체인가). */
  ownerName: string;
  defaultPrefix?: string;
  /** 채번되는 것의 이름 — 로봇 · 운반물은 시리얼, 설비는 자산번호(시안 `EquipMasterDetail`). */
  noun?: 'serial' | 'asset';
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();
  const schema = useMemo(
    () =>
      z.object({
        serial_prefix: z.string().trim().min(1, t('batch.validation.prefixRequired')),
        start_no: z.string().regex(/^\d+$/, t('batch.validation.integer')),
        count: z
          .string()
          .regex(/^\d+$/, t('batch.validation.integer'))
          .refine((s) => Number(s) >= 1 && Number(s) <= MAX_BATCH, t('batch.validation.countRange', { max: MAX_BATCH })),
        organization_id: z.string(),
      }),
    [t],
  );
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: { serial_prefix: defaultPrefix ?? '', start_no: '1', count: '1', organization_id: '' },
  });
  const [busy, setBusy] = useState(false);
  const prefix = form.watch('serial_prefix');
  const startRaw = form.watch('start_no');
  const countRaw = form.watch('count');

  // 생성될 시리얼 미리보기 — 서버와 같은 규칙(적은 자릿수를 지킨다).
  const preview = useMemo(() => {
    const start = Number(startRaw);
    const count = Number(countRaw);
    if (!prefix.trim() || !Number.isInteger(start) || !Number.isInteger(count) || count < 1) return [] as string[];
    const width = startRaw.length;
    const shown = Math.min(count, PREVIEW_HEAD + 1);
    const items: string[] = [];
    for (let i = 0; i < shown; i += 1) {
      const n = i === PREVIEW_HEAD && count > PREVIEW_HEAD + 1 ? start + count - 1 : start + i;
      items.push(`${prefix.trim()}${String(n).padStart(width, '0')}`);
    }
    return items;
  }, [prefix, startRaw, countRaw]);
  const count = Number(countRaw) || 0;

  const onSubmit = form.handleSubmit(async (values) => {
    setBusy(true);
    try {
      const body: Record<string, unknown> = {
        [ownerKey]: ownerId,
        serial_prefix: values.serial_prefix.trim(),
        start_no: Number(values.start_no),
        count: Number(values.count),
        digits: values.start_no.length,
        organization_id: values.organization_id || null,
      };
      const rows = await apiClient.post<unknown[]>(`/${resource}/batch`, body);
      dispatch(notificationEnqueued(t('batch.created', { count: rows.length }), 'success'));
      onCreated(rows.length);
      form.reset({ serial_prefix: values.serial_prefix, start_no: '1', count: '1', organization_id: '' });
      onClose();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      setBusy(false);
    }
  });

  return (
    <FormDialogFrame
      open={open}
      title={t('batch.title')}
      onSubmit={onSubmit}
      onClose={onClose}
      busy={busy}
      submitLabel={tc('action.add')}
      footerCaption={t('batch.footNote')}
    >
      <Typography variant="body2" color="text.secondary">
        {ownerName}
      </Typography>
      <Controller
        name="serial_prefix"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            label={t(noun === 'asset' ? 'batch.prefixAsset' : 'batch.prefix')}
            required
            autoFocus
            error={!!fieldState.error}
            helperText={
              fieldState.error?.message ??
              (defaultPrefix ? (
                // 「기본값은 **설정** 에서 바꿉니다」 — 설정은 링크다(시안 ②).
                <Trans
                  t={t}
                  i18nKey="batch.prefixDefaultHelp"
                  components={{ settingsLink: <Link component={RouterLink} to="/settings" /> }}
                />
              ) : (
                t('batch.prefixHelp')
              ))
            }
          />
        )}
      />
      <Box sx={{ display: 'flex', gap: 1.5 }}>
        <Controller
          name="start_no"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('batch.startNo')}
              required
              fullWidth
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('batch.startNoHelp')}
              slotProps={{ input: { inputMode: 'numeric' } }}
            />
          )}
        />
        <Controller
          name="count"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('batch.count')}
              required
              fullWidth
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('batch.countHelp', { max: MAX_BATCH })}
              slotProps={{ input: { inputMode: 'numeric' } }}
            />
          )}
        />
      </Box>
      <Box data-testid="batch-preview">
        <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.5 }}>
          {t(noun === 'asset' ? 'batch.previewAsset' : 'batch.preview', { count })}
        </Typography>
        <Stack direction="row" spacing={0.75} flexWrap="wrap" useFlexGap>
          {preview.map((serial, i) => (
            <Chip
              key={serial}
              size="small"
              variant="outlined"
              label={i === PREVIEW_HEAD ? `… ${serial}` : serial}
              sx={{ fontFamily: 'monospace' }}
            />
          ))}
        </Stack>
      </Box>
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
    </FormDialogFrame>
  );
}
