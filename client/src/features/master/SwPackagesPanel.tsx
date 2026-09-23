import { useEffect, useMemo, useState } from 'react';
import { Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import { Dns, LocalOffer } from '../../components/icons';
import { SwDrillCard } from './swParts';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import EditToggleBar from '../../components/master/EditToggleBar';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { SW_TARGET_DEVICE_TYPES, parseOsList, type SwTargetDeviceType } from './swPackageMeta';
import type { SwPanelProps } from './softwareScope';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';

type SwPackage = components['schemas']['SwPackage'];
type UpsertSwPackage = components['schemas']['UpsertSwPackage'];

/** 폼이 든 것 — 등록과 편집이 같은 모양을 쓴다. */
interface PackageDraft {
  name: string;
  target_device_type: SwTargetDeviceType;
  manufacturer_id: string | null;
  description: string;
}

const EMPTY_DRAFT: PackageDraft = {
  name: '',
  target_device_type: 'server',
  manufacturer_id: null,
  description: '',
};

/**
 * ① 계열 탭 — **모델 층** (ADR-046 1층, TASK-160 슬라이스 2).
 *
 * 0031 전까지 계열은 테이블이 아니라 *"`name` 이 같은 행들"* 이었다. 이 화면이
 * 그 실체화의 소비처다 — `+추가` 가 만드는 것은 파일도 버전도 아닌 **이름 하나**다.
 *
 * # 편집이 여는 것은 둘뿐이다
 *
 * **이름과 분류는 계열의 정체**라 여기서 안 바꾼다(시안 `editBar` 문구 그대로).
 * 이름을 바꾸면 그 이름으로 매니페스트를 쓴 릴리즈들과 어긋나고 — #144 가
 * *"이름은 세 곳에서 같아야 한다"* 를 실기동으로 배웠다 — 분류는 버전이 올라가도
 * 안 바뀌는 성질이라 애초에 이 층에 있는 것이다.
 */
export default function SwPackagesPanel({ scope, onDrill }: SwPanelProps) {
  const { t } = useTranslation('solution');
  // 계열 등록은 **Developer 전용**이다 — Administrator 도 못 한다 (#142, ADR-046 §3-1).
  const canRegister = usePermission('solution:package:register');
  const crud = useCrudResource<SwPackage, UpsertSwPackage>('sw-packages');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  // 제조사 선택기용. 목록·상세의 이름은 뷰가 `manufacturer_name` 으로 이미 싣는다.
  const { organizations } = useOrganizations();

  const [draft, setDraft] = useState<PackageDraft | null>(null);
  /**
   * 편집 중인 계열 id — `null` 이면 신규 등록(다이얼로그)이다. 편집은 카드 안이다(규칙 13 · TASK-189 A7):
   * 같은 초안을 쓰고, 격자의 제조사 · 설명 칸이 입력으로 풀린다.
   */
  const [editingId, setEditingId] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<SwPackage | null>(null);
  const [removing, setRemoving] = useState(false);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // 다른 탭에서 계열로 좁혀 들어왔으면 그 행을 골라 준다 — 좁힘만 걸고 선택을
  // 비워 두면 상세가 비고, 사용자는 방금 누른 것을 다시 눌러야 한다.
  const { packageId } = scope;
  useEffect(() => {
    if (packageId && selectedId !== packageId) {
      const row = crud.items.find((p) => p.id === packageId);
      if (row) toggle(row.id);
    }
    // 좁힘이 바뀔 때만 — 선택을 손으로 바꾼 뒤 되돌리지 않는다.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [packageId, crud.items]);

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('software.packages.columns.name'),
        flex: 1,
        minWidth: 170,
        renderCell: (params) => (
          <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600 }}>
            {String(params.value)}
          </Typography>
        ),
      },
      // 「분류」 열은 걷었다(🧭 6차 20) — 배너가 들고, 필터 콤보로 걸러낸다.
      {
        field: 'release_count',
        headerName: t('software.packages.columns.releases'),
        width: 84,
        align: 'right',
        headerAlign: 'right',
        sortable: false,
      },
      {
        field: 'latest_version',
        headerName: t('software.packages.columns.latest'),
        width: 110,
        sortable: false,
        renderCell: (params) =>
          params.value ? (
            <Chip color="primary" variant="outlined" label={String(params.value)} />
          ) : (
            // 릴리즈가 아직 없는 계열이다 — 부정문 대신 `—` 하나 (시안 A-1).
            <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>—</Typography>
          ),
      },
      {
        field: 'instance_count',
        headerName: t('software.packages.columns.instances'),
        width: 84,
        align: 'right',
        headerAlign: 'right',
        sortable: false,
      },
    ],
    [t],
  );

  const inlineEditing = !!selected && editingId === selected.id && draft !== null;
  function closeDraft() {
    setDraft(null);
    setEditingId(null);
  }
  function submit() {
    if (!draft) return;
    setSaving(true);
    const body: UpsertSwPackage = {
      name: draft.name.trim(),
      target_device_type: draft.target_device_type,
      manufacturer_id: draft.manufacturer_id,
      description: draft.description.trim() || null,
    };
    const done = editingId ? crud.update(editingId, body) : crud.create(body);
    done
      .then(closeDraft)
      .catch(() => {
        /* 실패 토스트는 useCrudResource 가 낸다 — 입력은 유지한다 */
      })
      .finally(() => setSaving(false));
  }

  return (
    <>
      <MasterDetailLayout
        placeholder={{
          title: t('software.packages.placeholderTitle'),
          description: t('software.packages.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('software.packages.title')}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggle}
            selectedRowId={selectedId}
            toolbarSlot={
              <>
                <SearchField placeholder={t('software.packages.filterPlaceholder')} onChange={onNameFilterChange} />
                <FilterSelect
                  label={t('software.packages.columns.target')}
                  value={crud.query.filters.target_device_type ?? ''}
                  onChange={(value) => patchFilter('target_device_type', value)}
                >
                  <MenuItem value="">{t('swPackages.filter.allTargets')}</MenuItem>
                  {SW_TARGET_DEVICE_TYPES.map((target) => (
                    <MenuItem key={target} value={target}>
                      {t(`swPackages.targets.${target}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
              </>
            }
            onAdd={
              canRegister
                ? () => {
                    setEditingId(null);
                    setDraft(EMPTY_DRAFT);
                  }
                : undefined
            }
            onDelete={
              canRegister
                ? (id) => setDeleting(crud.items.find((p) => p.id === id) ?? null)
                : undefined
            }
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              editing={inlineEditing}
              footer={
                inlineEditing ? (
                  <EditToggleBar
                    note={t('software.packages.form.editNote')}
                    onCancel={closeDraft}
                    onSave={submit}
                    saving={saving}
                  />
                ) : undefined
              }
              titleAdornment={
                <Chip
                  variant="outlined"
                  label={t(`swPackages.targets.${selected.target_device_type}`, {
                    defaultValue: selected.target_device_type,
                  })}
                />
              }
              subtitle={selected.description ?? undefined}
              onEdit={
                canRegister
                  ? () => {
                      setEditingId(selected.id);
                      setDraft({
                        name: selected.name,
                        target_device_type: selected.target_device_type as SwTargetDeviceType,
                        manufacturer_id: selected.manufacturer_id ?? null,
                        description: selected.description ?? '',
                      });
                    }
                  : undefined
              }
              attributes={[
                {
                  // 제조사 = **공급사 조직**이다. 이 설치본을 소유한 조직과 다른 축이고,
                  // 그 둘을 겹쳐 두었던 것이 「조직이 섞인다」를 만들었다 (#146).
                  label: t('software.packages.manufacturer'),
                  value: selected.manufacturer_name ?? null,
                  editor:
                    inlineEditing && draft ? (
                      <OrganizationSelect
                        organizations={organizations}
                        value={draft.manufacturer_id}
                        onChange={(value) => setDraft({ ...draft, manufacturer_id: value })}
                      />
                    ) : undefined,
                },
                {
                  // 배너 순서 = 제조사 · 분류 · 지원 OS · … (🧭 5차).
                  label: t('software.packages.columns.target'),
                  value: t(`swPackages.targets.${selected.target_device_type}`, { defaultValue: selected.target_device_type }),
                },
                {
                  // 지원 OS = 릴리즈 아티팩트 `os` 의 합집합(0071 · B67) — 읽기만, 편집이 열지 않는다.
                  // 릴리즈가 없으면 null → 「—」(시안 A-1).
                  label: t('software.packages.supportedOs'),
                  value:
                    parseOsList(selected.os_list)
                      .map((os) => t(`swPackages.os.${os}`, { defaultValue: os }))
                      .join(' · ') || null,
                },
                {
                  label: t('software.packages.columns.releases'),
                  value: String(selected.release_count),
                },
                {
                  label: t('software.packages.columns.latest'),
                  value: selected.latest_version ?? null,
                },
                {
                  label: t('software.packages.columns.instances'),
                  value: String(selected.instance_count),
                },
                {
                  label: t('swPackages.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(),
                },
                // 설명은 읽기에서 부제가 들고, 편집 중에만 격자 칸으로 선다.
                ...(inlineEditing && draft
                  ? [
                      {
                        label: t('swPackages.detail.description'),
                        value: '',
                        editor: (
                          <TextField
                            fullWidth
                            multiline
                            minRows={2}
                            label={t('swPackages.detail.description')}
                            value={draft.description}
                            onChange={(e) => setDraft({ ...draft, description: e.target.value })}
                          />
                        ),
                      },
                    ]
                  : []),
              ]}
            >
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t('software.packages.drillTitle')}
              </Typography>
              <Stack direction="row" spacing={1.25} sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                <SwDrillCard
                  icon={LocalOffer}
                  label={t('software.packages.drillReleases', { count: selected.release_count })}
                  sub={t('software.packages.drillReleasesSub')}
                  onClick={() =>
                    onDrill('releases', {
                      packageId: selected.id,
                      packageName: selected.name,
                      releaseId: undefined,
                      releaseLabel: undefined,
                    })
                  }
                />
                <SwDrillCard
                  icon={Dns}
                  label={t('software.packages.drillInstances', { count: selected.instance_count })}
                  sub={t('software.packages.drillInstancesSub')}
                  onClick={() =>
                    onDrill('instances', {
                      packageId: selected.id,
                      packageName: selected.name,
                      releaseId: undefined,
                      releaseLabel: undefined,
                    })
                  }
                />
              </Stack>
              <Stack spacing={0.75} sx={{ mt: 2.5 }}>
                <Typography sx={{ fontSize: fs.caption, color: 'probe.textFaint', lineHeight: 1.6 }}>
                  {t('software.packages.noteTargetIsProperty')}
                </Typography>
                <Typography sx={{ fontSize: fs.caption, color: 'probe.textFaint', lineHeight: 1.6 }}>
                  {t('software.packages.noteTargetIsLabel')}
                </Typography>
              </Stack>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudFormDialog
        open={draft !== null && editingId === null}
        title={t('software.packages.form.addTitle')}
        saving={saving}
        footerCaption={t('software.packages.form.permissionNote')}
        onClose={closeDraft}
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        {draft && (
          <Stack spacing={2}>
            <TextField
              autoFocus={!editingId}
              required
              fullWidth
              label={t('software.packages.columns.name')}
              helperText={t('software.packages.form.nameHelp')}
              value={draft.name}
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
            />
            <TextField
              select
              required
              fullWidth
              label={t('software.packages.columns.target')}
              helperText={t('software.packages.form.targetHelp')}
              value={draft.target_device_type}
              onChange={(e) =>
                setDraft({ ...draft, target_device_type: e.target.value as SwTargetDeviceType })
              }
            >
              {SW_TARGET_DEVICE_TYPES.map((target) => (
                <MenuItem key={target} value={target}>
                  {t(`swPackages.targets.${target}`)}
                </MenuItem>
              ))}
            </TextField>
            <OrganizationSelect
              organizations={organizations}
              value={draft.manufacturer_id}
              onChange={(value) => setDraft({ ...draft, manufacturer_id: value })}
              helperText={t('software.packages.form.manufacturerHelp')}
            />
            <TextField
              fullWidth
              multiline
              minRows={2}
              label={t('swPackages.detail.description')}
              value={draft.description}
              onChange={(e) => setDraft({ ...draft, description: e.target.value })}
            />
          </Stack>
        )}
      </CrudFormDialog>

      <ConfirmDeleteDialog
        open={deleting !== null}
        targetName={deleting?.name ?? ''}
        onConfirm={() => {
          if (!deleting) return;
          setRemoving(true);
          crud
            .remove(deleting.id)
            .then(() => setDeleting(null))
            .catch(() => {
              /* 참조가 남아 있으면 서버가 사유를 준다 — 다이얼로그 유지 */
            })
            .finally(() => setRemoving(false));
        }}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </>
  );
}
