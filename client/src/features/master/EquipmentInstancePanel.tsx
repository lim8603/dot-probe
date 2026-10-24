import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Box, Chip, Stack, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import BatchCreateDialog from '../../components/master/BatchCreateDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { type components } from '../../api/types';
import { systemName } from '../../lib/systemNames';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useBatchPrefix } from '../settings/useSettings';
import { fs } from '../../theme/tokens';

type EquipmentType = components['schemas']['EquipmentType'];
type Equipment = components['schemas']['Equipment'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

/** One entry of `Equipment.placements`, filled by the server view. */
interface EquipmentPlacement {
  solution_id: string;
  solution_name: string;
  map_id: string;
  lifecycle: string;
}
function placementsOf(unit: Equipment): EquipmentPlacement[] {
  if (!Array.isArray(unit.placements)) return [];
  return unit.placements.filter(
    (p): p is EquipmentPlacement =>
      typeof p === 'object' &&
      p !== null &&
      typeof (p as EquipmentPlacement).solution_name === 'string' &&
      typeof (p as EquipmentPlacement).lifecycle === 'string',
  );
}

/**
 * Equipment instances (installed units) registered with the selected type (`type_id` filter; the
 * instance tier of pattern B, ADR-062). It is the middle of the three columns: picking a row opens
 * that instance in the equipment properties card (`EquipmentUnitCard`) on the right.
 *
 * The parent renders it with `key={type.id}`, so switching types remounts the panel and
 * `useCrudResource` starts with the new `type_id` filter.
 *
 * Instances are created only here; the layout editor only places registered instances. The
 * placement column is the server's `placements`, and the "unplaced" filter is its shadow filter
 * `placed=false`. Adding instances goes through the batch dialog (the asset number prefix default
 * is a global setting).
 */
export default function EquipmentInstancePanel({
  type,
  canWrite,
  selectedUnitId,
  onSelectUnit,
  refreshToken,
}: {
  type: EquipmentType;
  canWrite: boolean;
  selectedUnitId: string | null;
  onSelectUnit: (unit: Equipment | null) => void;
  /** Changing the value reloads the list, after the card saves or swaps a type. */
  refreshToken: number;
}) {
  const { t } = useTranslation('solution');
  const crud = useCrudResource<Equipment, UpsertEquipment>('equipments', {
    filters: { type_id: type.id },
  });
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const unplacedOnly = crud.query.filters.placed === 'false';
  const [batchOpen, setBatchOpen] = useState(false);
  const defaultPrefix = useBatchPrefix('equipment');
  // Used only for delete confirmation; editing happens in the card.
  const noForm = useCallback(() => undefined, []);
  const edit = useCrudEditDialog<Equipment, UpsertEquipment>(crud, noForm);

  // Reload when the card saves or swaps. The latest `refresh` is kept in a ref so it runs only when the token changes.
  const refreshRef = useRef(crud.refresh);
  useEffect(() => {
    refreshRef.current = crud.refresh;
  });
  useEffect(() => {
    if (refreshToken > 0) refreshRef.current();
  }, [refreshToken]);
  // Close the card when the picked instance leaves the list (deleted or filtered out).
  useEffect(() => {
    if (selectedUnitId && !crud.loading && !crud.items.some((unit) => unit.id === selectedUnitId)) {
      onSelectUnit(null);
    }
  }, [selectedUnitId, crud.loading, crud.items, onSelectUnit]);

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('equipments.instances.columns.name'), flex: 1, minWidth: 100 },
      {
        // Placement: the solutions whose layout places this instance, with lifecycle; "unplaced" when none.
        field: 'placements',
        headerName: t('equipments.instances.columns.placement'),
        flex: 1,
        minWidth: 100,
        sortable: false,
        renderCell: (params) => {
          const placements = placementsOf(params.row as Equipment);
          if (placements.length === 0) {
            return (
              <Typography variant="body2" color="warning.main" noWrap>
                {t('equipments.instances.unplaced')}
              </Typography>
            );
          }
          const first = placements[0];
          return (
            <Stack sx={{ minWidth: 0 }}>
              <Typography variant="body2" noWrap>
                {first.solution_name}
              </Typography>
              <Typography variant="caption" color="text.secondary" noWrap>
                {t(`solutions.lifecycle.${first.lifecycle}`, first.lifecycle)}
                {placements.length > 1
                  ? ` · ${t('equipments.instances.morePlacements', { count: placements.length - 1 })}`
                  : ''}
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'organization_id',
        headerName: t('equipments.instances.columns.organization'),
        flex: 1,
        minWidth: 90,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
    ],
    [t, orgLabel],
  );

  return (
    <Box>
      <CrudTable
        header={
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="subtitle2">{t('equipments.instances.title')}</Typography>
            <Chip
              label={crud.total}
              color="primary"
              variant="outlined"
              sx={{ height: 20, fontSize: fs.tag, fontWeight: 700 }}
            />
            <Box sx={{ flex: 1 }} />
            {/* "All | unplaced" toggles the server's `placed` shadow filter. */}
            <Chip
              label={t('equipments.instances.filterAll')}
              color={unplacedOnly ? 'default' : 'primary'}
              variant="outlined"
              onClick={() => crud.patchFilter('placed', '')}
            />
            <Chip
              label={t('equipments.instances.filterUnplaced')}
              color={unplacedOnly ? 'primary' : 'default'}
              variant="outlined"
              onClick={() => crud.patchFilter('placed', 'false')}
            />
          </Stack>
        }
        columns={columns}
        rows={crud.items}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onAdd={canWrite ? () => setBatchOpen(true) : undefined}
        onRowClick={(id) =>
          onSelectUnit(id === selectedUnitId ? null : (crud.items.find((unit) => unit.id === id) ?? null))
        }
        selectedRowId={selectedUnitId}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
        // An instance placed on a layout cannot be deleted until the placement is removed; the tooltip says why.
        deleteBlockedReason={(unit) => {
          const count = placementsOf(unit).length;
          return count > 0 ? t('equipments.instances.deleteBlocked', { count }) : null;
        }}
      />

      <BatchCreateDialog
        // The prefix default can arrive after the first render; re-create the dialog when it changes.
        key={defaultPrefix ?? ''}
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        onCreated={() => crud.refresh()}
        resource="equipments"
        ownerKey="type_id"
        ownerId={type.id}
        ownerName={systemName(t, type.name, type.is_system)}
        defaultPrefix={defaultPrefix}
        noun="asset"
      />

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
