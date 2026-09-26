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
import { formatDate } from '../../lib/dateFormat';
import { SwDrillCard, SwOsBadges } from './swParts';
import type { SwPanelProps } from './softwareScope';
import { SearchField } from '../../components/master/FilterField';
import { MONO_FONT } from '../../theme/theme';

type SwRelease = components['schemas']['SwRelease'];
type SwReleaseDetail = components['schemas']['SwReleaseDetail'];

/**
 * Per-OS builds of one release. List rows fold them into `os_list`, so hash, signature and size
 * are fetched when the detail opens.
 */
function useArtifacts(releaseId: string | null) {
  const [fetched, setFetched] = useState<SwReleaseDetail | null>(null);
  const [prevId, setPrevId] = useState(releaseId);

  // Drop the old value during render when the selection changes: setState inside the effect
  // cascades renders and shows another release's hash for a frame.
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
 * Releases tab: the version layer (see ADR-046).
 *
 * A row is `(package, version)` and OS builds are artifacts under it: the Linux and Windows builds
 * of one version come from the same release, so they are not separate rows.
 *
 * Immutable once published, so there is no edit; to change something, upload a new version.
 */
export default function SwReleasesPanel({ scope, onDrill }: SwPanelProps) {
  const { t } = useTranslation('solution');
  // Registering a release is a catalog write too: Developer only.
  const canRegister = usePermission('solution:package:register');
  const crud = useCrudResource<SwRelease>('sw-releases');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const artifacts = useArtifacts(selected?.id ?? null);

  const [uploadOpen, setUploadOpen] = useState(false);
  // Changing the key on every open remounts the dialog, clearing previous input and result.
  const [uploadKey, setUploadKey] = useState(0);
  const [deleting, setDeleting] = useState<SwRelease | null>(null);
  const [removing, setRemoving] = useState(false);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('package_name', value);
  });

  // The shell owns the package scope; this panel only carries it into the server filter.
  const { packageId } = scope;
  useEffect(() => {
    patchFilter('package_id', packageId ?? '');
  }, [packageId, patchFilter]);

  const columns: GridColDef[] = [
    {
      field: 'package_name',
      headerName: t('software.releases.columns.name'),
      flex: 1,
      minWidth: 120,
      renderCell: (params) => (
        <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
          <Typography
            noWrap
            sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}
          >
            {String(params.row.package_name)}
          </Typography>
          {/* The sub-line is excluded from the cell's accessible name. */}
          <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
            {String(params.row.version)}
          </Typography>
        </Stack>
      ),
    },
    {
      field: 'os_list',
      headerName: t('swPackages.columns.os'),
      width: 76,
      sortable: false,
      renderCell: (params) => <SwOsBadges osList={parseOsList(String(params.value ?? ''))} />,
    },
    {
      // Every stored release passed signature verification, so this column is constant. A
      // `check-circle` icon (icon-map) with the word in a tooltip, not a text chip.
      field: '_signature',
      headerName: t('software.releases.columns.signature'),
      width: 60,
      sortable: false,
      filterable: false,
      align: 'center',
      headerAlign: 'center',
      renderCell: () => (
        <Tooltip title={t('swPackages.verified')}>
          <CheckCircle
            fontSize="small"
            color="success"
            role="img"
            aria-label={t('swPackages.verified')}
            aria-hidden={false}
          />
        </Tooltip>
      ),
    },
    {
      field: 'created_at',
      headerName: t('swPackages.columns.createdAt'),
      width: 100,
      renderCell: (params) => (
        <Typography sx={{ fontSize: fs.label, color: 'text.secondary' }}>{formatDate(String(params.value))}</Typography>
      ),
    },
  ];

  return (
    <>
      <MasterDetailLayout
        placeholder={{
          title: t('software.releases.placeholderTitle'),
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
                  {/*
 * Every stored build passed signature verification, so this chip is constant; a failed
 * verification is never registered.
 */}
                  <Chip color="success" variant="outlined" label={t('software.releases.allVerified')} />
                </>
              }
              // "Show package" is a text button in the header.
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
                { label: t('software.package'), value: selected.package_name },
                {
                  // Inherited from the package; a release has no value of its own.
                  label: t('software.packages.columns.target'),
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
                  value: formatDate(selected.created_at),
                },
                { label: t('software.releases.notes'), value: null, pending: true },
              ]}
            >
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t('swPackages.detail.artifactsTitle')}
              </Typography>
              {artifacts === null ? (
                <Typography variant="body2" color="text.secondary">
                  {t('swPackages.detail.familyLoading')}
                </Typography>
              ) : (
                // Artifact table: header strip plus OS, size, SHA-256 and signature.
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
                          {/* The hash is an identifier, so monospace; head and tail shown, the full value in the tooltip. */}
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
                            {/* Every stored build passed signature verification. */}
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
              /* useCrudResource shows the failure toast; the dialog stays open. */
            })
            .finally(() => setRemoving(false));
        }}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </>
  );
}
