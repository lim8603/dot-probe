import { useState } from 'react';
import { MenuItem, Stack, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';

const CUSTOM = '__custom__';

/**
 * 콤보 + 「직접 입력…」 탈출구 하나 (규칙 23 · 디자인 D3 · 시안 `RobotMasterDetail` 배터리 · 통신).
 *
 * 목록은 계약(카탈로그)이 주고, 목록 밖 값은 반드시 나오므로 마지막 항목 「직접 입력…」이
 * 텍스트 칸을 연다. 저장 값은 문자열 하나 — 목록 값이든 손으로 친 값이든 같은 자리에 산다.
 */
export default function PickOrTypeField({
  label,
  value,
  onChange,
  options,
  placeholder,
  disabled,
  testId,
}: {
  label: string;
  value: string;
  onChange: (next: string) => void;
  options: readonly string[];
  placeholder?: string;
  disabled?: boolean;
  testId?: string;
}) {
  const { t } = useTranslation('common');
  const inList = value === '' || options.includes(value);
  // 목록 밖 값으로 열렸거나 「직접 입력…」을 골랐으면 텍스트 칸이 선다.
  const [custom, setCustom] = useState(!inList);
  const showText = custom || !inList;

  return (
    <Stack spacing={1} sx={{ width: '100%' }}>
      <TextField
        select
        size="small"
        label={label}
        value={showText ? CUSTOM : value}
        disabled={disabled}
        fullWidth
        inputProps={{ 'data-testid': testId }}
        onChange={(event) => {
          if (event.target.value === CUSTOM) {
            setCustom(true);
            onChange('');
            return;
          }
          setCustom(false);
          onChange(event.target.value);
        }}
      >
        <MenuItem value="">
          <em>{t('pickOrType.none')}</em>
        </MenuItem>
        {options.map((option) => (
          <MenuItem key={option} value={option}>
            {option}
          </MenuItem>
        ))}
        <MenuItem value={CUSTOM}>{t('pickOrType.custom')}</MenuItem>
      </TextField>
      {showText && (
        <TextField
          size="small"
          label={t('pickOrType.customLabel', { label })}
          value={value}
          placeholder={placeholder}
          disabled={disabled}
          fullWidth
          autoFocus={custom}
          onChange={(event) => onChange(event.target.value)}
        />
      )}
    </Stack>
  );
}
