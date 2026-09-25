import { useMemo, useState } from 'react';
import { Box, Chip, Stack, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import WorkInstructionAddDialog from './WorkInstructionAddDialog';
import WorkInstructionDetailPanel from './WorkInstructionDetailPanel';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';
import { OrganizationFilter } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';
import { SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';
import { formatDate } from '../../lib/dateFormat';

type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type UpsertPack = components['schemas']['UpsertPack'];

/**
 * Work instruction master data view: pack list with the detail (header and rich steps) beside it.
 *
 * A work instruction is a rich guide the robot reads and interprets. Selecting a pack opens its
 * detail on the right, where steps are edited and saved in place. Creation goes through the
 * "+ Add" dialog (`WorkInstructionAddDialog`: import a pack file or start blank). The detail is
 * the nested `PackDetail` shape and is handled with `apiClient` directly; only the list sits on the
 * shared CRUD frame (`useCrudResource`). The detail panel builds its own `MasterDetailShell`
 * (tabs, edit toggle, versions, references).
 */
export default function WorkInstructionsView() {
  const { t } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  // Default sort is updated descending, so a pack just created or edited is at the top of the
  // first page and the automatic selection after create is not cut off by a page boundary.
  const crud = useCrudResource<WorkInstructionPack, UpsertPack>('work-instructions', {
    sort: 'updated_at:desc',
  });
  const grid = useCrudGridModels(crud);
  // Delete is a trash icon at the end of the list row. The detail GET returns the nested
  // `PackDetail`, which does not fit `useCrudEditDialog`'s delete wiring (it re-reads the row), so
  // the confirmation opens straight from the list row.
  const [deleting, setDeleting] = useState<WorkInstructionPack | null>(null);
  const [removing, setRemoving] = useState(false);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const [createOpen, setCreateOpen] = useState(false);

  const select = (id: string) => {
    if (selectedId !== id) toggle(id);
  };

  // Open a newly created pack: snap the sort back to newest first (setSort also resets to page
  // 0), even if the user re-sorted by another column, so the new pack is at the top of the first
  // page before selecting it. Otherwise it could be off the current page and the detail would
  // silently not open.
  const revealNewest = (id: string) => {
    crud.setSort('updated_at:desc');
    select(id);
  };

  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // The list carries only what is needed to pick; the hash is not listed.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('workInstructions.columns.name'),
        flex: 1,
        minWidth: 180,
        // The head version `v{n}` is a grey badge next to the name instead of its own column; the badge is excluded from the accessible name.
        renderCell: (params) => (
          <Stack direction="row" spacing={0.75} sx={{ alignItems: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.name)}
            </Typography>
            <Chip aria-hidden label={`v${String(params.row.version)}`} sx={{ height: 18, fontSize: fs.tag, fontWeight: 700, flex: 'none' }} />
          </Stack>
        ),
      },
      {
        field: 'updated_at',
        headerName: t('workInstructions.columns.updatedAt'),
        width: 120,
        valueFormatter: (value: string) => formatDate(value),
      },
    ],
    [t],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('workInstructions.detail.placeholderTitle'),
          description: t('workInstructions.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('workInstructions.title')}
            titleAdornment={<PageGuide page="workInstructions" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={(id) => toggle(id)}
            selectedRowId={selectedId}
            toolbarSlot={
              <>
                <SearchField placeholder={t('workInstructions.filterPlaceholder')} onChange={onNameFilterChange} />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite ? () => setCreateOpen(true) : undefined}
            onDelete={canWrite ? (id) => setDeleting(crud.items.find((p) => p.id === id) ?? null) : undefined}
            // A pack pinned by solutions cannot be deleted: disabled trash icon with the reason.
            deleteBlockedReason={(row) => (row.referenced_by_count > 0 ? t('workInstructions.detail.referencedHint') : null)}
          />
        }
        detail={
          selected ? (
            <WorkInstructionDetailPanel
              key={selected.id}
              pack={selected}
              canWrite={canWrite}
              onChanged={() => crud.refresh()}
            />
          ) : null
        }
      />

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
              /* When solutions still pin it, the server gives the reason (toast); the dialog stays open. */
            })
            .finally(() => setRemoving(false));
        }}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />

      {createOpen && (
        <WorkInstructionAddDialog
          open
          onClose={() => setCreateOpen(false)}
          onCreated={(created) => {
            setCreateOpen(false);
            revealNewest(created.pack.id);
          }}
        />
      )}
    </Box>
  );
}
