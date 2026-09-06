import { useEffect, useState } from 'react';
import { Autocomplete, TextField } from '@mui/material';
import { apiClient } from '../../api/client';

/**
 * 「제안 + 새 값 입력」 한 칸 (디자인 2차 A · TASK-176 ②⑧).
 *
 * 서버가 `GET /{resource}/field-values/{field}` 로 돌려주는 **이미 쓴 값**을
 * 제안으로 보이고, 목록에 없는 값도 그대로 받는다(freeSolo). 어휘를 코드에
 * 못 박지 않는다 — 현장이 처음 쓰는 낱말이 다음 사람의 제안이 된다.
 * 목록을 못 받으면 빈 제안으로 조용히 선다(입력은 막히지 않는다).
 */
export default function SuggestField({
  resource,
  field,
  value,
  onChange,
  label,
  helperText,
  placeholder,
}: {
  /** API 자원 경로 조각 — `payloads` · `robot-models`. */
  resource: string;
  /** 서버 화이트리스트에 있는 필드 이름. */
  field: string;
  value: string;
  onChange: (value: string) => void;
  label: string;
  helperText?: string;
  placeholder?: string;
}) {
  const [options, setOptions] = useState<string[]>([]);
  useEffect(() => {
    let cancelled = false;
    apiClient
      .get<string[]>(`/${resource}/field-values/${field}`)
      .then((values) => {
        if (!cancelled) setOptions(values);
      })
      .catch(() => {
        if (!cancelled) setOptions([]);
      });
    return () => {
      cancelled = true;
    };
  }, [resource, field]);

  return (
    <Autocomplete
      freeSolo
      options={options}
      value={value}
      inputValue={value}
      onInputChange={(_, next) => onChange(next)}
      onChange={(_, next) => onChange(typeof next === 'string' ? next : (next ?? ''))}
      renderInput={(params) => (
        <TextField {...params} label={label} helperText={helperText} placeholder={placeholder} />
      )}
    />
  );
}
