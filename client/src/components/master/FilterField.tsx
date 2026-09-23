import type { ReactNode } from 'react';
import { InputAdornment, TextField } from '@mui/material';
import { Search as SearchIcon } from '../icons';

/**
 * 목록 툴바의 필터 두 조각 — 452 px 좌측 목록에서 한 줄로 서도록 떠 있는 라벨을 걷는다(TASK-189 A1).
 * 축 이름은 「전체 …」 항목 글자와 `aria-label` 이 든다.
 */

interface SearchFieldProps {
  placeholder: string;
  defaultValue?: string;
  onChange: (value: string) => void;
}

/** 검색 칸 — 돋보기가 왼쪽에 선다. 이름은 placeholder 가 든다. */
export function SearchField({ placeholder, defaultValue, onChange }: SearchFieldProps) {
  return (
    <TextField
      placeholder={placeholder}
      defaultValue={defaultValue}
      onChange={(e) => onChange(e.target.value.trim())}
      sx={{ flex: '1 1 140px', minWidth: 100 }}
      slotProps={{
        htmlInput: { 'aria-label': placeholder },
        input: {
          startAdornment: (
            <InputAdornment position="start" sx={{ color: 'probe.textFaint' }}>
              <SearchIcon sx={{ fontSize: 16 }} />
            </InputAdornment>
          ),
        },
      }}
    />
  );
}

interface FilterSelectProps {
  /** 축 이름 — 화면에는 없고 `aria-label` 로만 선다. */
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** 첫 항목은 「전체 …」(값 `''`) — 축 이름을 글자로 든다. */
  children: ReactNode;
}

/** 필터 콤보 — 라벨 없이 고른 값(「전체 조직」 등)이 곧 표시다. 폭이 모자라면 글자가 줄임표로 줄어든다. */
export function FilterSelect({ label, value, onChange, children }: FilterSelectProps) {
  return (
    <TextField
      select
      value={value}
      onChange={(e) => onChange(e.target.value)}
      sx={{ flex: '0 1 auto', minWidth: 88, maxWidth: 200 }}
      slotProps={{ select: { displayEmpty: true, inputProps: { 'aria-label': label } } }}
    >
      {children}
    </TextField>
  );
}
