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

type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type UpsertPack = components['schemas']['UpsertPack'];

/**
 * 작업지시서 기준정보 뷰 — 마스터(팩 목록) + 디테일(머리 + 리치 스텝)
 * (TASK-137, ui_spec §3.1.1 / 시안 `WorkInstructionMasterDetail`).
 *
 * 작업지시서 = 로봇이 읽고 해석하는 해석형 리치 가이드(§F). 목록에서 팩을
 * 고르면 **오른쪽**에 상세가 열리고, Draft 는 그 자리에서 스텝을 편집·저장한다.
 * 생성은 「+ 추가」 다이얼로그(팩 파일 임포트 | 빈 초안 · `WorkInstructionAddDialog`),
 * 상세/승인 액션은 `PackDetail`(중첩) 형태라 `apiClient` 로 직접 다루고,
 * 목록만 공통 CRUD 프레임(`useCrudResource`)에 얹는다.
 *
 * #111 시안 정합: 상세를 목록 아래가 아니라 옆에 둔다(`MasterDetailLayout`). 상세 패널이
 * `MasterDetailShell` 을 스스로 세운다(TASK-177 S2 — 탭 둘 · 편집 토글 · 버전 탭 · 참조 표).
 * 승인 워크플로는 서버 0053 에서 걷었다(ADR-065 결정 7).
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
  // 삭제 = 목록 행 끝 휴지통 하나(🧭 5차 a). 상세 GET 은 중첩 `PackDetail` 이라 `useCrudEditDialog` 의
  // 삭제 배선(행 재조회)이 맞지 않는다 — 목록 행으로 바로 확인 다이얼로그를 세운다(SwPackages 관용구).
  const [deleting, setDeleting] = useState<WorkInstructionPack | null>(null);
  const [removing, setRemoving] = useState(false);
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
  // 두지 않는다(디자인 2차 A — 이름 아래 해시 조각 제거).
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('workInstructions.columns.name'),
        flex: 1,
        minWidth: 180,
        // 머리 버전 `v{n}` 은 이름 옆 회색 배지(시안) — 열을 따로 세우지 않는다. 배지는 접근성 이름에서 뺀다.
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
        valueFormatter: (value: string) => new Date(value).toLocaleDateString(i18n.language),
      },
    ],
    [t, i18n.language],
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
            // 핀한 솔루션이 있으면 지울 수 없다 — 꺼진 휴지통 + 사유(🧭 6차 규칙 2).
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
              /* 핀한 솔루션이 남아 있으면 서버가 사유를 준다(토스트) — 다이얼로그 유지 */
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
