import type { ReactNode } from 'react';
import { Box, Button, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

export interface EditToggleBarProps {
  /**
   * 핀 안내 — 초안 아닌 솔루션이 머리를 핀한 수와 저장이 낳을 버전([[pinNoteFor]]).
   * `null` 이면 제자리 저장이라 그렇게 말한다. `undefined` = 이 도메인은 안내가 없다
   * (작업양식은 저장마다 새 버전이라 늘 `{ count: 0, next }` 꼴로 넘긴다).
   */
  pinNote?: { count: number; next: number } | null;
  /**
   * 버전 없는 도메인의 안내 한 줄(시안 `saveHintText` — 사용자 「역할을 바꾸면 권한 표가
   * 함께 바뀝니다」 · 설비 타입 「개체 n대의 표시가 함께 바뀝니다」). `pinNote` 가 없을 때 그 자리.
   */
  note?: ReactNode;
  /** 머리 버전 — 제자리 안내 문구에 쓴다. 버전 없는 도메인은 생략. */
  head?: number;
  onCancel: () => void;
  onSave: () => void;
  saving?: boolean;
  /** 고친 것이 없거나 검증에 걸려 저장할 수 없을 때. */
  saveDisabled?: boolean;
}

/**
 * 「편집」 토글의 **저장 막대** — 카드 바닥에 서는 한 줄(디자인 B 답: 핀 안내는 저장
 * 막대 · 낱말은 「취소 / 저장」 — 「되돌리기」는 버전 복원 전용이다 · TASK-177 S1).
 *
 * 카드는 읽기로 열리고 「편집」을 눌러야 값이 풀린다. 이 막대는 편집 중에만 서며,
 * 왼쪽에 이 저장이 무엇을 낳는지(제자리 / v{n+1})를 적는다 — 되돌릴 수 없는 갈림을
 * 알리는 유일한 자리다. 호출자는 `MasterDetailShell.footer` 에 꽂는다.
 */
export default function EditToggleBar({
  pinNote,
  note: plainNote,
  head,
  onCancel,
  onSave,
  saving,
  saveDisabled,
}: EditToggleBarProps) {
  const { t } = useTranslation('common');
  const note =
    pinNote === undefined
      ? plainNote ?? null
      : pinNote === null
        ? t('editBar.inPlace', { version: head })
        : pinNote.count > 0
          ? t('editBar.pinned', { count: pinNote.count, next: pinNote.next })
          : t('editBar.always', { next: pinNote.next });
  return (
    <Stack
      direction="row"
      alignItems="center"
      spacing={1.25}
      role="toolbar"
      aria-label={t('editBar.label')}
      data-testid="edit-toggle-bar"
      sx={{ px: 2.5, py: 1.25, borderTop: 1, borderColor: 'divider', bgcolor: 'action.hover', flex: 'none' }}
    >
      {note && (
        <Typography
          noWrap
          data-testid="edit-toggle-note"
          sx={{ fontSize: fs.label, fontWeight: 600, color: pinNote ? 'warning.main' : 'text.secondary', minWidth: 0 }}
        >
          {note}
        </Typography>
      )}
      <Box sx={{ flex: 1 }} />
      <Button variant="outlined" color="inherit" onClick={onCancel} disabled={saving}>
        {t('action.cancel')}
      </Button>
      <Button variant="contained" onClick={onSave} disabled={saving || saveDisabled} data-testid="edit-toggle-save">
        {t('action.save')}
      </Button>
    </Stack>
  );
}
