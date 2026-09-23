import type { ReactNode } from 'react';
import { Controller, type Control, type FieldValues, type Path } from 'react-hook-form';
import {
  FormControlLabel,
  FormHelperText,
  Grid,
  InputAdornment,
  MenuItem,
  Switch,
  TextField,
} from '@mui/material';
import type { SpecFieldDef } from './schemaSpec';

export interface SchemaFieldsProps<T extends FieldValues> {
  /** 렌더할 필드 정의 (스키마 순서). */
  fields: SpecFieldDef[];
  control: Control<T>;
  /** 폼 값 안에서 필드 값들이 사는 오브젝트 경로 (예: `specs`). */
  namePrefix: string;
  /** 라벨 — i18n 키 조회, 폴백은 스키마 `title`. */
  getLabel: (field: SpecFieldDef) => string;
  /** 헬퍼 텍스트 (없으면 빈 문자열). */
  getHelp: (field: SpecFieldDef) => string;
  /** enum 선택지 라벨. */
  getOptionLabel: (field: SpecFieldDef, option: string) => ReactNode;
}

/**
 * JSON Schema 유래 동적 폼 필드 (TASK-058C).
 *
 * 시각 기준 = Claude Design `DynamicPropertiesForm.dc.html`(J3 시안):
 * 숫자 = 단위 어도먼트 입력(2열), enum = 셀렉트, boolean = 스위치+설명.
 * 스키마 해석은 [`specFieldsOf`](./schemaSpec.ts), 값 변환은
 * `seedSpecValues`/`specsToProperties` — 이 컴포넌트는 렌더만 한다.
 * 선택지 밖의 현재 enum 값은 선택지에 덧붙여 표시한다(저장값 원문 보존).
 */
export default function SchemaFields<T extends FieldValues>({
  fields,
  control,
  namePrefix,
  getLabel,
  getHelp,
  getOptionLabel,
}: SchemaFieldsProps<T>) {
  return (
    <Grid container spacing={2}>
      {fields.map((field) => {
        const name = `${namePrefix}.${field.key}` as Path<T>;
        const label = getLabel(field);
        const help = getHelp(field);
        // 시안 J3: 숫자 필드는 2열 그리드, 셀렉트/스위치는 전폭.
        const size = field.kind === 'number' ? { xs: 12, sm: 6 } : { xs: 12 };

        return (
          <Grid key={field.key} size={size}>
            <Controller
              name={name}
              control={control}
              render={({ field: rhf, fieldState }) => {
                if (field.kind === 'boolean') {
                  return (
                    <>
                      <FormControlLabel
                        control={
                          <Switch checked={rhf.value === true} onChange={(_, v) => rhf.onChange(v)} />
                        }
                        label={label}
                      />
                      {help && <FormHelperText sx={{ mt: -0.5 }}>{help}</FormHelperText>}
                    </>
                  );
                }
                if (field.kind === 'enum') {
                  const options = field.options ?? [];
                  // 저장값이 선택지 밖이어도(레거시/API 유래) 보이고 유지되게 덧붙인다.
                  const current = typeof rhf.value === 'string' ? rhf.value : '';
                  const withCurrent =
                    current && !options.includes(current) ? [...options, current] : options;
                  return (
                    <TextField
                      {...rhf}
                      select
                      fullWidth
                      label={label}
                      required={field.required}
                      error={!!fieldState.error}
                      helperText={fieldState.error?.message ?? help}
                    >
                      {withCurrent.map((option) => (
                        <MenuItem key={option} value={option}>
                          {getOptionLabel(field, option)}
                        </MenuItem>
                      ))}
                    </TextField>
                  );
                }
                return (
                  <TextField
                    {...rhf}
                    fullWidth
                    label={label}
                    required={field.required}
                    error={!!fieldState.error}
                    helperText={fieldState.error?.message ?? help}
                    slotProps={{
                      input: {
                        inputMode: field.kind === 'number' ? 'decimal' : undefined,
                        endAdornment: field.unit ? (
                          <InputAdornment position="end" className="probe-unit">{field.unit}</InputAdornment>
                        ) : undefined,
                      },
                    }}
                  />
                );
              }}
            />
          </Grid>
        );
      })}
    </Grid>
  );
}
