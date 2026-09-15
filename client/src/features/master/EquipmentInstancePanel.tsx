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
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useBatchPrefix } from '../settings/useSettings';
import { formatPortSummary } from './equipmentPorts';
import { portsOf, summarizePorts } from '../../components/master/equipmentPortList';

type EquipmentType = components['schemas']['EquipmentType'];
type Equipment = components['schemas']['Equipment'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

/** `Equipment.placements` 한 항목 — 서버 뷰(0040)가 채운다. */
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
 * 설비 개체(설치 유닛) 목록 — 선택된 타입으로 등록된 개체만 보인다(`type_id` 필터 ·
 * Pattern B 의 인스턴스 tier, ADR-062 ②). 세 칸의 가운데이며, 행을 고르면 오른쪽
 * 「설비 속성」 카드(`EquipmentUnitCard`)가 그 개체를 든다(Master #201 「설비만 세 칸」) —
 * 편집 다이얼로그는 은퇴했다.
 *
 * 부모(EquipmentsView)가 `key={type.id}` 로 렌더하므로 타입을 바꾸면 이 패널이
 * 재마운트되고 `useCrudResource` 의 초기 필터가 새 type_id 로 고정된다.
 *
 * 개체는 **여기서만 만든다** — 레이아웃 편집기는 등록된 개체를 골라 놓기만 한다(Master #182).
 * 「설치 위치」는 서버 `placements`이고, 「미배치」 필터는 그 그림자 `placed=false` 다(S3).
 * 개체 추가 = 일괄 다이얼로그(자산번호 접두어 기본값은 전역 설정).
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
  /** 값이 바뀌면 목록을 다시 읽는다 — 카드가 저장 · 교체한 뒤. */
  refreshToken: number;
}) {
  const { t, i18n } = useTranslation('solution');
  const crud = useCrudResource<Equipment, UpsertEquipment>('equipments', {
    filters: { type_id: type.id },
  });
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const unplacedOnly = crud.query.filters.placed === 'false';
  const [batchOpen, setBatchOpen] = useState(false);
  const defaultPrefix = useBatchPrefix('equipment');
  const portSummary = formatPortSummary(type.ports, t);
  // 삭제 확인만 쓴다 — 편집은 카드에서 한다.
  const noForm = useCallback(() => undefined, []);
  const edit = useCrudEditDialog<Equipment, UpsertEquipment>(crud, noForm);

  // 카드가 저장 · 교체하면 다시 읽는다. 최신 `refresh` 는 ref 로 쥔다 — 토큰이 바뀔 때만 부른다.
  const refreshRef = useRef(crud.refresh);
  useEffect(() => {
    refreshRef.current = crud.refresh;
  });
  useEffect(() => {
    if (refreshToken > 0) refreshRef.current();
  }, [refreshToken]);
  // 고른 개체가 목록에서 사라지면(삭제 · 필터) 카드도 닫는다.
  useEffect(() => {
    if (selectedUnitId && !crud.loading && !crud.items.some((unit) => unit.id === selectedUnitId)) {
      onSelectUnit(null);
    }
  }, [selectedUnitId, crud.loading, crud.items, onSelectUnit]);

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('equipments.instances.columns.name'), flex: 1, minWidth: 150 },
      {
        // 「설치 위치」 = 이 개체를 가리키는 도면(솔루션 · 라이프사이클). 없으면 「미배치」.
        field: 'placements',
        headerName: t('equipments.instances.columns.placement'),
        flex: 1,
        minWidth: 140,
        sortable: false,
        renderCell: (params) => {
          const placements = placementsOf(params.row as Equipment);
          if (placements.length === 0) {
            return (
              <Chip
                size="small"
                color="warning"
                variant="outlined"
                label={t('equipments.instances.unplaced')}
                sx={{ height: 22, fontSize: 11.5 }}
              />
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
        field: 'ports',
        headerName: t('equipments.instances.columns.ports'),
        width: 118,
        sortable: false,
        renderCell: (params) => (
          <Typography variant="body2" noWrap>
            {summarizePorts(portsOf((params.row as Equipment).ports), t)}
          </Typography>
        ),
      },
      {
        field: 'organization_id',
        headerName: t('equipments.instances.columns.organization'),
        width: 140,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
      {
        field: 'created_at',
        headerName: t('equipments.instances.columns.registeredAt'),
        width: 150,
        valueFormatter: (value: string) => new Date(value).toLocaleDateString(i18n.language),
      },
    ],
    [t, i18n.language, orgLabel],
  );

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
        {/* 「포트」 = 타입의 포트 배열 요약 — 개체 포트가 이 배열을 따른다(ADR-066 결정 4). */}
        <Chip
          size="small"
          variant="outlined"
          label={portSummary ?? t('equipments.ports.none')}
          sx={{ height: 20, fontSize: 11.5, color: portSummary ? 'text.secondary' : 'text.disabled' }}
        />
        <Box sx={{ flex: 1 }} />
        {/* 「전체 | 미배치」 — 서버 `placed` 그림자 필터(0041). */}
        <Chip
          size="small"
          label={t('equipments.instances.filterAll')}
          color={unplacedOnly ? 'default' : 'primary'}
          variant={unplacedOnly ? 'outlined' : 'filled'}
          onClick={() => crud.patchFilter('placed', '')}
          sx={{ height: 22, fontSize: 11.5 }}
        />
        <Chip
          size="small"
          label={t('equipments.instances.filterUnplaced')}
          color={unplacedOnly ? 'primary' : 'default'}
          variant={unplacedOnly ? 'filled' : 'outlined'}
          onClick={() => crud.patchFilter('placed', 'false')}
          sx={{ height: 22, fontSize: 11.5 }}
        />
      </Stack>
      <CrudTable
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
        // 도면에 놓인 개체는 지우지 않는다 — 배치를 먼저 걷는다(디자인 🧭 2026-09-15).
        deletableRow={(unit) => placementsOf(unit).length === 0}
      />

      <BatchCreateDialog
        // 설정이 늦게 오면 접두어 기본값이 첫 렌더에 없다 — 값이 바뀌면 다시 세운다.
        key={defaultPrefix ?? ''}
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        onCreated={() => crud.refresh()}
        resource="equipments"
        ownerKey="type_id"
        ownerId={type.id}
        ownerName={type.name}
        defaultPrefix={defaultPrefix}
        noun="asset"
      />

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
