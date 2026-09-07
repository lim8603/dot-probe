import { useMemo, useState } from 'react';
import { Box, Chip, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import WorkInstructionAddDialog from './WorkInstructionAddDialog';
import WorkInstructionDetailPanel from './WorkInstructionDetailPanel';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { statusChipColor } from './workInstructionMeta';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';
import { OrganizationFilter } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';

type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type UpsertPack = components['schemas']['UpsertPack'];

/**
 * 작업지시서 기준정보 뷰 — 마스터(팩 목록) + 디테일(승인 헤더 + 리치 스텝)
 * (TASK-137, ui_spec §3.1.1 / 시안 `WorkInstructionMasterDetail`).
 *
 * 작업지시서 = 로봇이 읽고 해석하는 해석형 리치 가이드(§F). 목록에서 팩을
 * 고르면 **오른쪽**에 상세가 열리고, Draft 는 그 자리에서 스텝을 편집·저장한다.
 * 생성은 「+ 추가」 다이얼로그(팩 파일 임포트 | 빈 초안 · `WorkInstructionAddDialog`),
 * 상세/승인 액션은 `PackDetail`(중첩) 형태라 `apiClient` 로 직접 다루고,
 * 목록만 공통 CRUD 프레임(`useCrudResource`)에 얹는다.
 *
 * #111 시안 정합: 상세를 목록 아래가 아니라 옆에 둔다(`MasterDetailLayout`).
 * 이 뷰는 상세 패널이 **자체 헤더**(`ApprovalWorkflowHeader` = 이름·상태·해시·
 * 승인 액션)를 이미 갖고 있어 `MasterDetailShell` 로 감싸지 않는다 — 감싸면
 * 제목이 두 번 나온다. 시안도 이 화면만 속성 격자 없이 헤더 → 스크롤 본문이다.
 *
 * 승인 워크플로 철거 · 버전 탭 · 참조 솔루션 표는 TASK-177(ADR-065).
 */
export default function WorkInstructionsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  // 수정일 내림차순 기본 정렬 — 방금 만든/편집한 팩이 첫 페이지 최상단에 와
  // 생성·clone 직후 자동 선택(디테일 열림)이 페이지 경계에 걸리지 않는다.
  const crud = useCrudResource<WorkInstructionPack, UpsertPack>('work-instructions', {
    sort: 'updated_at:desc',
  });
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  const [createOpen, setCreateOpen] = useState(false);

  const select = (id: string) => {
    if (selectedId !== id) toggle(id);
  };

  // 생성/clone 직후 새 Draft 를 열기 — 사용자가 목록을 다른 컬럼으로 재정렬한
  // 상태라도 최신순으로 스냅해(setSort 는 page 0 리셋 포함) 새 팩이 첫 페이지
  // 최상단에 오게 한 뒤 선택한다. 그렇지 않으면 새 팩이 현재 페이지 밖이라
  // 디테일이 조용히 안 열릴 수 있다.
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

  // 좌측 452 px 에 맞춰 **고르기 위한 정보**만 남긴다(시안 좌측). 해시는 목록에
  // 두지 않는다(디자인 2차 A — 이름 아래 해시 조각 제거); 버전 `v{n}` 은 TASK-177.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('workInstructions.columns.name'),
        flex: 1,
        minWidth: 180,
        renderCell: (params) => (
          <Typography noWrap sx={{ fontSize: 13.5, fontWeight: 600, lineHeight: 1.3 }}>
            {String(params.row.name)}
          </Typography>
        ),
      },
      {
        field: 'approval_state',
        headerName: t('workInstructions.columns.status'),
        width: 110,
        renderCell: (params) => (
          <Chip
            size="small"
            color={statusChipColor(String(params.value))}
            variant={params.value === 'Superseded' ? 'outlined' : 'filled'}
            label={t(`workInstructions.status.${String(params.value)}`, String(params.value))}
          />
        ),
      },
      {
        field: 'updated_at',
        headerName: t('workInstructions.columns.updatedAt'),
        width: 120,
        valueFormatter: (value: string) => new Date(value).toLocaleDateString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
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
                <TextField
                  size="small"
                  placeholder={t('workInstructions.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite ? () => setCreateOpen(true) : undefined}
          />
        }
        detail={
          selected ? (
            <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', p: 2.5 }}>
              <WorkInstructionDetailPanel
                key={selected.id}
                pack={selected}
                canWrite={canWrite}
                onChanged={() => crud.refresh()}
                onCloned={(newId) => revealNewest(newId)}
                onDeleted={() => {
                  if (selectedId) toggle(selectedId);
                  crud.refresh();
                }}
              />
            </Box>
          ) : null
        }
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
