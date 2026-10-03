import { useState } from 'react';
import { Alert, Button, Chip, Tooltip, Typography } from '@mui/material';
import type { ChipProps } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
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
import { SearchField } from '../../components/master/FilterField';
import { formatDate } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { errorText } from './refusalText';

type SwUpdateSignal = components['schemas']['SwUpdateSignal'];

/** Statuses a person can act on, and how each reads. */
const STATUS_CHIP: Record<string, Pick<ChipProps, 'color' | 'variant'>> = {
  pending: { color: 'default', variant: 'outlined' },
  installing: { color: 'default', variant: 'outlined' },
  installed: { color: 'success', variant: 'filled' },
  failed: { color: 'warning', variant: 'filled' },
  abandoned: { color: 'default', variant: 'outlined' },
};

function StatusChip({ status }: { status: string }) {
  const { t } = useTranslation('solution');
  return (
    <Chip
      size="small"
      {...(STATUS_CHIP[status] ?? STATUS_CHIP.pending)}
      label={t(`software.updates.status.${status}`, { defaultValue: status })}
      sx={{ height: 20, fontSize: fs.tag }}
    />
  );
}

/**
 * Updates tab: the software updates the fleet handed over, one row per robot parked at its service
 * point for a release.
 *
 * A failed install leaves the robot parked with an alarm in the fleet view; this is where a person
 * settles it: install again, or give the update up so the robot goes back to work on the version it
 * rolled back to. Both are Administrator and above (server `require_sw_install`). Rows are written by
 * the fleet's signal and the install worker, so there is no add or delete.
 */
export default function SwUpdatesPanel() {
  const { t } = useTranslation('solution');
  const canSettle = usePermission('solution:sw:install');
  const crud = useCrudResource<SwUpdateSignal>('sw-update-signals');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ tone: 'success' | 'error'; text: string } | null>(null);
  const [abandoning, setAbandoning] = useState<SwUpdateSignal | null>(null);

  const { patchFilter } = crud;
  const onSerialFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('robot_serial', value);
  });

  const releaseLabel = (row: SwUpdateSignal) =>
    row.package_name ? `${row.package_name} ${row.release_version ?? ''}`.trim() : row.release_id;

  const act = (row: SwUpdateSignal, action: 'retry' | 'abandon') => {
    setBusy(true);
    setNotice(null);
    apiClient
      .post(`/sw-update-signals/${row.id}/${action}`, {})
      .then(() => {
        setNotice({ tone: 'success', text: t(`software.updates.${action}Done`) });
        crud.refresh();
      })
      .catch((e: Error) => setNotice({ tone: 'error', text: errorText(t, e) }))
      .finally(() => {
        setBusy(false);
        setAbandoning(null);
      });
  };

  const columns: GridColDef[] = [
    {
      field: 'robot_serial',
      headerName: t('software.updates.columns.robot'),
      flex: 1,
      minWidth: 110,
      renderCell: (params) => (
        <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600 }}>
          {String(params.value)}
        </Typography>
      ),
    },
    {
      field: 'package_name',
      headerName: t('software.updates.columns.release'),
      flex: 1,
      minWidth: 110,
      renderCell: (params) => (
        <Typography noWrap sx={{ fontSize: fs.label, color: 'text.secondary' }}>
          {releaseLabel(params.row as SwUpdateSignal)}
        </Typography>
      ),
    },
    {
      field: 'status',
      headerName: t('software.updates.columns.status'),
      width: 92,
      renderCell: (params) => <StatusChip status={String(params.value)} />,
    },
    {
      field: 'signaled_at',
      headerName: t('software.updates.columns.signaledAt'),
      width: 100,
      renderCell: (params) => (
        <Typography sx={{ fontSize: fs.label, color: 'text.secondary' }}>{formatDate(String(params.value))}</Typography>
      ),
    },
  ];

  // An install in progress is neither installed again nor given up: the host agent is mid-way.
  const settleLock =
    selected?.status === 'installing'
      ? t('software.updates.installingLocked')
      : selected && !['failed', 'pending'].includes(selected.status)
        ? t('software.updates.settledLocked')
        : '';

  return (
    <>
      <MasterDetailLayout
        placeholder={{ title: t('software.updates.placeholderTitle') }}
        list={
          <CrudTable
            title={t('software.updates.title')}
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
              <SearchField placeholder={t('software.updates.filterPlaceholder')} onChange={onSerialFilterChange} />
            }
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={`${selected.robot_serial} · ${releaseLabel(selected)}`}
              titleAdornment={<StatusChip status={selected.status} />}
              actions={
                canSettle ? (
                  <>
                    <Tooltip title={selected.status === 'failed' ? '' : settleLock || t('software.updates.retryOnlyFailed')}>
                      <span>
                        <Button
                          variant="outlined"
                          color="inherit"
                          data-sw-update-retry
                          disabled={busy || selected.status !== 'failed'}
                          onClick={() => act(selected, 'retry')}
                        >
                          {t('software.updates.retry')}
                        </Button>
                      </span>
                    </Tooltip>
                    <Tooltip title={settleLock}>
                      <span>
                        <Button
                          variant="outlined"
                          color="error"
                          data-sw-update-abandon
                          disabled={busy || settleLock !== ''}
                          onClick={() => setAbandoning(selected)}
                        >
                          {t('software.updates.abandon')}
                        </Button>
                      </span>
                    </Tooltip>
                  </>
                ) : undefined
              }
              notice={
                notice ? (
                  <Alert severity={notice.tone} onClose={() => setNotice(null)}>
                    {notice.text}
                  </Alert>
                ) : undefined
              }
              attributes={[
                { label: t('software.updates.columns.robot'), value: selected.robot_serial },
                { label: t('software.updates.columns.release'), value: releaseLabel(selected) },
                { label: t('software.updates.attrs.failureReason'), value: selected.failure_reason ?? null },
                { label: t('software.updates.columns.signaledAt'), value: formatDate(selected.signaled_at) },
                {
                  label: t('software.updates.attrs.attemptedAt'),
                  value: selected.attempted_at ? formatDate(selected.attempted_at) : null,
                },
                {
                  label: t('software.updates.attrs.completedAt'),
                  value: selected.completed_at ? formatDate(selected.completed_at) : null,
                },
                {
                  label: t('software.updates.attrs.fleet'),
                  value:
                    selected.completed_at == null
                      ? null
                      : selected.fleet_reported_at
                        ? t('software.updates.fleetHeard', { at: formatDate(selected.fleet_reported_at) })
                        : t('software.updates.fleetOwed'),
                },
              ]}
            >
              <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
                {t('software.updates.why')}
              </Typography>
            </MasterDetailShell>
          ) : null
        }
      />

      <ConfirmDeleteDialog
        open={abandoning !== null}
        targetName={abandoning ? `${abandoning.robot_serial} · ${releaseLabel(abandoning)}` : ''}
        title={t('software.updates.abandonTitle')}
        message={t('software.updates.abandonMessage', {
          name: abandoning ? `${abandoning.robot_serial} · ${releaseLabel(abandoning)}` : '',
        })}
        caption={t('software.updates.abandonCaption')}
        confirmLabel={t('software.updates.abandon')}
        onConfirm={() => abandoning && act(abandoning, 'abandon')}
        onClose={() => setAbandoning(null)}
        deleting={busy}
      />
    </>
  );
}
