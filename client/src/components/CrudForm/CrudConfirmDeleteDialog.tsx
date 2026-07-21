import ConfirmDeleteDialog from './ConfirmDeleteDialog';
import type { UseCrudEditDialogResult } from '../../hooks/useCrudEditDialog';

export interface CrudConfirmDeleteDialogProps<
  T extends { id: string; updated_at: string },
  TUpsert,
> {
  /** `useCrudEditDialog` 결과 — 삭제 확인 배선을 통째로 위임한다. */
  edit: UseCrudEditDialogResult<T, TUpsert>;
  /** 확인 문구에 넣을 대상 이름. 생략 시 `row.name` (인스턴스류는 시리얼 등 지정). */
  targetName?: (row: T) => string;
}

/**
 * `useCrudEditDialog` ↔ [`ConfirmDeleteDialog`](./ConfirmDeleteDialog.tsx)
 * 표준 배선 (#104 클라 공통화). `edit` 기반이 아닌 커스텀 삭제 플로우
 * (SwPackagesView 등)는 종전대로 `ConfirmDeleteDialog` 를 직접 쓴다.
 */
export default function CrudConfirmDeleteDialog<
  T extends { id: string; updated_at: string },
  TUpsert,
>({ edit, targetName }: CrudConfirmDeleteDialogProps<T, TUpsert>) {
  const row = edit.deleting?.row;
  const name = row
    ? (targetName?.(row) ?? (row as { name?: string }).name ?? '')
    : '';

  return (
    <ConfirmDeleteDialog
      open={edit.deleting !== null}
      targetName={name}
      onConfirm={() => void edit.confirmDelete()}
      onClose={edit.closeDelete}
      deleting={edit.removing}
    />
  );
}
