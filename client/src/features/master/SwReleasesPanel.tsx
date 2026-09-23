import { useEffect, useState } from 'react';
import { Box, Button, Chip, Stack, Tooltip, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import { CheckCircle, Dns } from '../../components/icons';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import SwPackageUploadDialog from './SwPackageUploadDialog';
import { formatFileSize, parseOsList } from './swPackageMeta';
import { fs } from '../../theme/tokens';
import { SwDrillCard, SwOsBadges } from './swParts';
import type { SwPanelProps } from './softwareScope';
import { SearchField } from '../../components/master/FilterField';
import { MONO_FONT } from '../../theme/theme';

type SwRelease = components['schemas']['SwRelease'];
type SwReleaseDetail = components['schemas']['SwReleaseDetail'];

/**
 * 한 릴리즈가 들고 있는 **OS별 빌드**. 목록 행은 `os_list` 로 접어 오므로
 * 해시·서명·크기는 상세를 열 때 따로 받는다(0031 — 파일이 아티팩트로 내려갔다).
 */
function useArtifacts(releaseId: string | null) {
  const [fetched, setFetched] = useState<SwReleaseDetail | null>(null);
  const [prevId, setPrevId] = useState(releaseId);

  // 선택이 바뀌면 **렌더 중에** 옛 값을 버린다 — effect 안에서 setState 를 부르면
  // 연쇄 렌더가 되고, 그 사이 한 프레임 동안 **다른 릴리즈의 해시**가 보인다.
  if (releaseId !== prevId) {
    setPrevId(releaseId);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!releaseId) return undefined;
    let cancelled = false;
    void apiClient
      .get<SwReleaseDetail>(`/sw-releases/${releaseId}`)
      .then((detail) => {
        if (!cancelled) setFetched(detail);
      })
      .catch(() => {
        if (!cancelled) setFetched(null);
      });
    return () => {
      cancelled = true;
    };
  }, [releaseId]);

  return fetched?.id === releaseId ? fetched.artifacts : null;
}

/**
 * ② 릴리즈 탭 — **버전 층** (ADR-046 2층).
 *
 * 한 행이 `(계열, 버전)` 이고 OS 빌드는 그 아래 아티팩트다 — 같은 버전의 Linux
 * 빌드와 Windows 빌드는 **한 판에서 나온 것**이라 두 행으로 두지 않는다(§D1).
 *
 * **발행 후 불변**이라 편집이 없다. 고치려면 새 버전을 올린다.
 *
 * ⚠ 이 패널의 몸통은 옛 `SwPackagesView.tsx` 에서 왔다 — 그 파일은 이름과 달리
 * 처음부터 릴리즈 화면이었고(0031 개명이 파일 이름까지 오지 않았다), 슬라이스 2
 * 가 그 이름을 제자리로 돌린다.
 */
export default function SwReleasesPanel({ scope, onDrill }: SwPanelProps) {
  const { t, i18n } = useTranslation('solution');
  // 릴리즈 등록도 카탈로그 쓰기다 — 사다리 맨 위 한 칸 (ADR-046 §3-1).
  const canRegister = usePermission('solution:package:register');
  const crud = useCrudResource<SwRelease>('sw-releases');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const artifacts = useArtifacts(selected?.id ?? null);

  const [uploadOpen, setUploadOpen] = useState(false);
  // 열 때마다 key 를 갈아 다이얼로그를 리마운트한다 — 이전 입력/결과 초기화.
  const [uploadKey, setUploadKey] = useState(0);
  const [deleting, setDeleting] = useState<SwRelease | null>(null);
  const [removing, setRemoving] = useState(false);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('package_name', value);
  });

  // 계열 좁힘은 **셸이 든다** — 이 패널은 그것을 서버 필터로 옮기기만 한다.
  const { packageId } = scope;
  useEffect(() => {
    patchFilter('package_id', packageId ?? '');
  }, [packageId, patchFilter]);

  const columns: GridColDef[] = [
    {
      field: 'package_name',
      headerName: t('software.releases.columns.name'),
      flex: 1,
      minWidth: 180,
      renderCell: (params) => (
        <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
          <Typography
            noWrap
            sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}
          >
            {String(params.row.package_name)}
          </Typography>
          {/* 서브라인은 셀 접근성 이름에서 제외 (BackgroundsView 와 동일 규율). */}
          <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'text.disabled' }}>
            {String(params.row.version)}
          </Typography>
        </Stack>
      ),
    },
    {
      field: 'os_list',
      headerName: t('swPackages.columns.os'),
      width: 92,
      sortable: false,
      renderCell: (params) => <SwOsBadges osList={parseOsList(String(params.value ?? ''))} />,
    },
    {
      // 저장된 릴리즈는 전부 서명 검증을 통과했다(BR-SOL-04) — 그래서 이 열은 상수다.
      // 글자 칩 대신 `check-circle`(icon-map §19) · 낱말은 툴팁이 든다.
      field: '_signature',
      headerName: t('software.releases.columns.signature'),
      width: 72,
      sortable: false,
      filterable: false,
      align: 'center',
      headerAlign: 'center',
      renderCell: () => (
        <Tooltip title={t('swPackages.verified')}>
          <CheckCircle fontSize="small" color="success" role="img" aria-label={t('swPackages.verified')} />
        </Tooltip>
      ),
    },
    {
      field: 'created_at',
      headerName: t('swPackages.columns.createdAt'),
      width: 116,
      renderCell: (params) => (
        <Typography sx={{ fontSize: fs.label, color: 'text.secondary' }}>
          {new Date(String(params.value)).toLocaleDateString(i18n.language)}
        </Typography>
      ),
    },
  ];

  return (
    <>
      <MasterDetailLayout
        placeholder={{
          title: t('software.releases.placeholderTitle'),
          description: t('software.releases.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('software.releases.title')}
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
              <SearchField placeholder={t('swPackages.filterPlaceholder')} onChange={onNameFilterChange} />
            }
            onAdd={
              canRegister
                ? () => {
                    setUploadKey((k) => k + 1);
                    setUploadOpen(true);
                  }
                : undefined
            }
            onDelete={
              canRegister
                ? (id) => setDeleting(crud.items.find((r) => r.id === id) ?? null)
                : undefined
            }
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={`${selected.package_name} ${selected.version}`}
              titleAdornment={
                <>
                  <Chip variant="outlined" label={t('swPackages.detail.immutable')} />
                  {/* 저장된 빌드는 전부 서명 검증을 통과한 것이다 (BR-SOL-04) —
                      그래서 이 칩은 상수다. 검증 실패는 등록 자체가 안 된다. */}
                  <Chip color="success" variant="outlined" label={t('software.releases.allVerified')} />
                </>
              }
              // 「계열 보기」 = 머리 글자 버튼(규칙 38 · 시안 `goPkgOfRel`) — 드릴 줄에서 올라왔다.
              actions={
                <Button
                  variant="outlined"
                  color="inherit"
                  onClick={() =>
                    onDrill('packages', {
                      packageId: selected.package_id,
                      packageName: selected.package_name,
                      releaseId: undefined,
                      releaseLabel: undefined,
                    })
                  }
                >
                  {t('software.releases.drillPackage')}
                </Button>
              }
              attributes={[
                { label: t('software.packages.columns.name'), value: selected.package_name },
                {
                  // 계열에서 상속된다 — 릴리즈가 따로 들지 않는다 (§D3).
                  label: t('swPackages.columns.target'),
                  value: t(`swPackages.targets.${selected.target_device_type}`, {
                    defaultValue: selected.target_device_type,
                  }),
                },
                {
                  label: t('swPackages.columns.os'),
                  value: parseOsList(selected.os_list)
                    .map((os) => t(`swPackages.os.${os}`, { defaultValue: os }))
                    .join(' · '),
                },
                {
                  label: t('software.releases.columns.artifacts'),
                  value: t('software.releases.artifactCount', { count: selected.artifact_count }),
                },
                {
                  label: t('swPackages.columns.size'),
                  value:
                    selected.total_size_bytes === 0
                      ? null
                      : formatFileSize(selected.total_size_bytes),
                },
                {
                  label: t('swPackages.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                },
                // 빌드가 실어 오는 값이고 서버 계약이 아직 없다 (#113 관용구).
                { label: t('software.releases.notes'), value: null, pending: true },
              ]}
            >
              <Stack direction="row" alignItems="center" spacing={1} sx={{ mb: 1.25 }}>
                <Typography variant="subtitle2">{t('swPackages.detail.artifactsTitle')}</Typography>
                <Chip label={t('software.releases.artifactsHint')} sx={{ height: 20, fontSize: fs.tag }} />
              </Stack>
              {artifacts === null ? (
                <Typography variant="body2" color="text.secondary">
                  {t('swPackages.detail.familyLoading')}
                </Typography>
              ) : (
                // 아티팩트 표 — 머리 띠 + OS · 크기 · SHA-256 · 서명(시안 `artTableHead`).
                <Box
                  role="table"
                  aria-label={t('swPackages.detail.artifactsTitle')}
                  sx={{ border: 1, borderColor: 'divider', borderRadius: 1.5, overflow: 'hidden' }}
                >
                  {[null, ...artifacts].map((artifact) => (
                    <Box
                      key={artifact?.id ?? 'head'}
                      role="row"
                      sx={{
                        display: 'grid',
                        gridTemplateColumns: '120px 100px minmax(0, 1fr) 96px',
                        alignItems: 'center',
                        columnGap: 1.5,
                        px: 1.5,
                        minHeight: artifact ? 40 : 34,
                        ...(artifact
                          ? { borderTop: 1, borderColor: 'divider' }
                          : { bgcolor: 'probe.bgSubtle' }),
                        '& > [role=columnheader]': { fontSize: fs.tableHead, fontWeight: 600, color: 'text.secondary' },
                      }}
                    >
                      {artifact === null ? (
                        <>
                          <Box role="columnheader">{t('software.releases.artifactColumns.os')}</Box>
                          <Box role="columnheader">{t('software.releases.artifactColumns.size')}</Box>
                          <Box role="columnheader">{t('software.releases.artifactColumns.hash')}</Box>
                          <Box role="columnheader" sx={{ textAlign: 'center' }}>
                            {t('software.releases.artifactColumns.signature')}
                          </Box>
                        </>
                      ) : (
                        <>
                          <Typography role="cell" sx={{ fontSize: fs.body, fontWeight: 600 }}>
                            {t(`swPackages.os.${artifact.os}`, { defaultValue: artifact.os })}
                          </Typography>
                          <Typography role="cell" sx={{ fontSize: fs.label, color: 'text.secondary' }}>
                            {artifact.file_size_bytes == null ? '—' : formatFileSize(artifact.file_size_bytes)}
                          </Typography>
                          {/* 해시는 식별자라 고정폭(답 7ⓒ 과 같은 근거) · 앞뒤만 보이고 전체는 툴팁. */}
                          <Tooltip title={artifact.package_hash}>
                            <Typography
                              role="cell"
                              noWrap
                              sx={{ fontSize: fs.code, fontFamily: MONO_FONT, color: 'text.secondary' }}
                            >
                              {artifact.package_hash.slice(0, 12)}⋯{artifact.package_hash.slice(-4)}
                            </Typography>
                          </Tooltip>
                          <Box role="cell" sx={{ textAlign: 'center' }}>
                            {/* 저장된 빌드는 전부 서명 검증을 통과했다(BR-SOL-04). */}
                            <Chip color="success" label={t('swPackages.verified')} sx={{ height: 20, fontSize: fs.tag }} />
                          </Box>
                        </>
                      )}
                    </Box>
                  ))}
                </Box>
              )}

              <Typography variant="subtitle2" sx={{ mt: 2.5, mb: 1.25 }}>
                {t('software.releases.drillTitle')}
              </Typography>
              <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                <SwDrillCard
                  icon={Dns}
                  label={t('software.releases.drillInstances')}
                  sub={t('software.releases.drillInstancesSub')}
                  onClick={() =>
                    onDrill('instances', {
                      packageId: selected.package_id,
                      packageName: selected.package_name,
                      releaseId: selected.id,
                      releaseLabel: `${selected.package_name} ${selected.version}`,
                    })
                  }
                />
              </Stack>

              <Box sx={{ mt: 2.5 }}>
                <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', lineHeight: 1.6 }}>
                  {t('software.releases.noteOneVersionManyBuilds')}
                </Typography>
                <Typography sx={{ fontSize: fs.caption, color: 'text.disabled', lineHeight: 1.6 }}>
                  {t('software.releases.noteFrozenAtUpload')}
                </Typography>
              </Box>
            </MasterDetailShell>
          ) : null
        }
      />

      <SwPackageUploadDialog
        key={uploadKey}
        open={uploadOpen}
        onClose={() => setUploadOpen(false)}
        onUploaded={crud.refresh}
      />

      <ConfirmDeleteDialog
        open={deleting !== null}
        targetName={deleting ? `${deleting.package_name} ${deleting.version}` : ''}
        onConfirm={() => {
          if (!deleting) return;
          setRemoving(true);
          crud
            .remove(deleting.id)
            .then(() => setDeleting(null))
            .catch(() => {
              /* 실패 토스트는 useCrudResource 가 처리 — 다이얼로그 유지 */
            })
            .finally(() => setRemoving(false));
        }}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </>
  );
}
