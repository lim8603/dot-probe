import { useCallback, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../app/hooks';
import { notificationEnqueued } from '../features/ui/uiSlice';
import { ApiError } from '../api/types';
import type { UseCrudResourceResult } from './useCrudResource';

/**
 * CRUD 다이얼로그 안무 공통 훅 (TASK-058B — 058A 리뷰 백로그).
 *
 * `useCrudResource` 위에서 뷰마다 반복되던 편집/삭제 상태 기계를 묶는다:
 * - 편집 진입 = 단건 조회로 최신 데이터 + ETag 확보 → `resetForm(data)`
 * - 저장 = create/update 분기, 412 는 conflict 배너로 전환(다이얼로그 유지)
 * - 삭제 = 진입 시 ETag 확보, 412 는 경고 토스트 + 목록 새로고침
 * - 진입/재조회 실패(예: 방금 삭제된 행)는 에러 토스트 + 목록 새로고침
 *
 * 폼 자체(rhf+zod 스키마, 필드)와 값↔DTO 매핑은 뷰 몫 — `resetForm` 콜백으로
 * 위임한다 (`null` = 생성 모드 초기화).
 */

export interface EditingMeta {
  id: string;
  etag: string | null;
  updatedAt: string;
}

type CrudLike<T, TUpsert> = Pick<
  UseCrudResourceResult<T, TUpsert>,
  'getForEdit' | 'create' | 'update' | 'remove' | 'refresh'
>;

export interface UseCrudEditDialogResult<T, TUpsert> {
  /** 폼 다이얼로그 상태 — `closed` | `create` | `edit`. */
  dialog: 'closed' | 'create' | 'edit';
  /** 편집 중인 행의 낙관 잠금 메타 (생성 모드면 null). */
  editing: EditingMeta | null;
  conflict: boolean;
  saving: boolean;
  /** 삭제 확인 대기 중인 행 (없으면 null). */
  deleting: { row: T; etag: string | null } | null;
  removing: boolean;
  openCreate: () => void;
  openEdit: (id: string | number) => Promise<void>;
  openDelete: (id: string | number) => Promise<void>;
  /** conflict 배너의 "다시 불러오기" — 최신 데이터·ETag 로 폼을 갱신한다. */
  reloadConflicted: () => Promise<void>;
  /** 저장 — `dialog` 모드에 따라 create/update. 412 는 conflict 로 전환. */
  submit: (body: TUpsert) => Promise<void>;
  confirmDelete: () => Promise<void>;
  closeDialog: () => void;
  closeDelete: () => void;
}

export function useCrudEditDialog<T extends { id: string; updated_at: string }, TUpsert>(
  crud: CrudLike<T, TUpsert>,
  /** 폼 초기화 콜백 — `null` 이면 생성 모드 기본값으로 리셋. */
  resetForm: (data: T | null) => void,
): UseCrudEditDialogResult<T, TUpsert> {
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  // crud 객체 자체는 렌더마다 새로 만들어지므로, 안정적인 개별 메서드에만
  // 의존한다 — 콜백 아이덴티티가 매 렌더 뒤집히는 것을 막는다.
  const { getForEdit, create, update, remove, refresh } = crud;
  const [dialog, setDialog] = useState<'closed' | 'create' | 'edit'>('closed');
  const [editing, setEditing] = useState<EditingMeta | null>(null);
  const [conflict, setConflict] = useState(false);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<{ row: T; etag: string | null } | null>(null);
  const [removing, setRemoving] = useState(false);

  // 진입/재조회 실패(예: 다른 사용자가 방금 삭제한 행)의 공통 복구 경로 —
  // 무피드백 클릭이 되지 않도록 토스트 후 목록을 새로고침한다.
  const recover = useCallback(
    (error: unknown, closeDialog = false) => {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      if (closeDialog) setDialog('closed');
      refresh();
    },
    [dispatch, tc, refresh],
  );

  const loadForEdit = useCallback(
    async (id: string) => {
      const { data, etag } = await getForEdit(id);
      setEditing({ id, etag, updatedAt: data.updated_at });
      resetForm(data);
      setConflict(false);
    },
    [getForEdit, resetForm],
  );

  const openCreate = useCallback(() => {
    resetForm(null);
    setConflict(false);
    setEditing(null);
    setDialog('create');
  }, [resetForm]);

  const openEdit = useCallback(
    async (id: string | number) => {
      try {
        await loadForEdit(String(id));
        setDialog('edit');
      } catch (error) {
        recover(error);
      }
    },
    [loadForEdit, recover],
  );

  const reloadConflicted = useCallback(async () => {
    if (!editing) return;
    try {
      await loadForEdit(editing.id);
    } catch (error) {
      recover(error, true);
    }
  }, [editing, loadForEdit, recover]);

  const openDelete = useCallback(
    async (id: string | number) => {
      try {
        const { data, etag } = await getForEdit(String(id));
        setDeleting({ row: data, etag });
      } catch (error) {
        recover(error);
      }
    },
    [getForEdit, recover],
  );

  const submit = useCallback(
    async (body: TUpsert) => {
      setSaving(true);
      try {
        if (dialog === 'edit' && editing) {
          await update(editing.id, body, editing.etag);
        } else {
          await create(body);
        }
        setDialog('closed');
      } catch (error) {
        if (error instanceof ApiError && error.status === 412) setConflict(true);
        // 그 외 에러 토스트는 useCrudResource 가 처리 — 다이얼로그는 유지한다.
      } finally {
        setSaving(false);
      }
    },
    [create, update, dialog, editing],
  );

  const confirmDelete = useCallback(async () => {
    if (!deleting) return;
    setRemoving(true);
    try {
      await remove(deleting.row.id, deleting.etag);
      setDeleting(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        // 삭제 충돌: 대상이 그 사이 수정됨 — 닫고 새로고침해 최신 상태를 보인다.
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDeleting(null);
        refresh();
      }
      // 그 외 실패 토스트는 훅이 처리 — 다이얼로그는 유지.
    } finally {
      setRemoving(false);
    }
  }, [remove, refresh, deleting, dispatch, tc]);

  return {
    dialog,
    editing,
    conflict,
    saving,
    deleting,
    removing,
    openCreate,
    openEdit,
    openDelete,
    reloadConflicted,
    submit,
    confirmDelete,
    closeDialog: useCallback(() => setDialog('closed'), []),
    closeDelete: useCallback(() => setDeleting(null), []),
  };
}
