import { useState } from 'react';
import { TextField } from '@mui/material';
import { UnitTag } from './CardRow';
import { RIGHT_INPUT } from './fieldStyles';

/**
 * 수치 한 칸 — 적는 동안은 초안 문자열을 들고 Enter · 포커스 이탈에 한 번 반영한다. 제어 숫자 칸은
 * 「1.」을 치는 순간 점을 지우고 키마다 이력이 쌓인다. `type="number"` 는 쓰지 않는다(스피너가
 * 좁은 칸의 값을 가린다). `value` 가 null 이면 빈 칸이고, 비워서 반영하면 `onCommit(null)`.
 * 레이아웃 편집기 카드와 배경 편집기 보정 패널이 같은 조각을 쓴다.
 */
export default function NumberField({
  value,
  onCommit,
  unit,
  readOnly,
  testId,
  ariaLabel,
  placeholder,
  min,
}: {
  value: number | null;
  onCommit: (next: number | null) => void;
  unit?: string;
  readOnly: boolean;
  testId?: string;
  ariaLabel: string;
  placeholder?: string;
  min?: number;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = draft ?? (value === null ? '' : String(Math.round(value * 1000) / 1000));
  const commit = () => {
    if (draft === null) return;
    setDraft(null);
    if (draft.trim() === '') {
      if (value !== null) onCommit(null);
      return;
    }
    const parsed = Number(draft);
    if (!Number.isFinite(parsed)) return;
    const bounded = min !== undefined ? Math.max(min, parsed) : parsed;
    if (bounded !== value) onCommit(bounded);
  };
  return (
    <TextField
      size="small"
      fullWidth
      value={shown}
      disabled={readOnly}
      placeholder={placeholder}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        else if (event.key === 'Escape') setDraft(null);
      }}
      slotProps={{
        htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal', 'aria-label': ariaLabel, 'data-testid': testId },
        input: unit ? { endAdornment: <UnitTag>{unit}</UnitTag> } : undefined,
      }}
    />
  );
}
