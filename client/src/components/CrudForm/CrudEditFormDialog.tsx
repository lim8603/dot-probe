import type { FormEventHandler, ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import CrudFormDialog from './CrudFormDialog';
import { formatDateTime } from '../../lib/dateFormat';
import type { UseCrudEditDialogResult } from '../../hooks/useCrudEditDialog';

export interface CrudEditFormDialogProps<
  T extends { id: string; updated_at: string },
  TUpsert,
> {
  /** `useCrudEditDialog` 결과 — 다이얼로그 상태 배선을 통째로 위임한다. */
  edit: UseCrudEditDialogResult<T, TUpsert>;
  createTitle: string;
  editTitle: string;
  /** rhf `handleSubmit(onValid)` 래퍼. */
  onSubmit: FormEventHandler<HTMLFormElement>;
  /** 짧은 추가 다이얼로그 — 440. */
  narrow?: boolean;
  children: ReactNode;
}

/**
 * `useCrudEditDialog` ↔ [`CrudFormDialog`](./CrudFormDialog.tsx) 표준 배선
 * (#104 클라 공통화 — 세션 로그 #088~#090 이월분).
 *
 * 11개 뷰가 동일하게 반복하던 open/title/saving/conflict/onReload/
 * footerCaption 8-prop 블록을 `edit` 객체 하나로 흡수한다. 마지막 수정
 * 캡션은 공통 `crud.lastEdited` 키를 쓴다(뷰별 동일 문자열이었음).
 * 폼 필드(children)와 rhf/zod 는 종전대로 뷰 몫.
 */
export default function CrudEditFormDialog<
  T extends { id: string; updated_at: string },
  TUpsert,
>({ edit, createTitle, editTitle, onSubmit, narrow, children }: CrudEditFormDialogProps<T, TUpsert>) {
  const { t } = useTranslation('common');

  return (
    <CrudFormDialog
      open={edit.dialog !== 'closed'}
      title={edit.dialog === 'edit' ? editTitle : createTitle}
      onSubmit={onSubmit}
      onClose={edit.closeDialog}
      narrow={narrow}
      // 추가 다이얼로그의 제출은 여는 버튼과 같은 낱말 「추가」다(시안 · 규칙 1). 편집은 「저장」.
      submitLabel={edit.dialog === 'create' ? t('action.add') : undefined}
      saving={edit.saving}
      conflict={edit.conflict}
      onReload={() => void edit.reloadConflicted()}
      footerCaption={
        edit.dialog === 'edit' && edit.editing
          ? t('crud.lastEdited', {
              when: formatDateTime(edit.editing.updatedAt),
            })
          : undefined
      }
    >
      {children}
    </CrudFormDialog>
  );
}
