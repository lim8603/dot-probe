import type { ReactElement, ReactNode } from 'react';
import { Controller, type Control, type FieldValues, type Path } from 'react-hook-form';
import { FormControlLabel, Grid, MenuItem, Stack, Switch, TextField, Tooltip } from '@mui/material';
import type { SpecFieldDef } from './schemaSpec';
import { CardRow } from '../master/CardRow';
import { COMBO_CHEVRON_LEFT_SX, RIGHT_INPUT } from '../master/fieldStyles';
import { unitAdornment } from '../master/withUnit';

export interface SchemaFieldsProps<T extends FieldValues> {
  /** 렌더할 필드 정의 (스키마 순서). */
  fields: SpecFieldDef[];
  control: Control<T>;
  /** 폼 값 안에서 필드 값들이 사는 오브젝트 경로 (예: `specs`). */
  namePrefix: string;
  /** 라벨 — i18n 키 조회, 폴백은 스키마 `title`. */
  getLabel: (field: SpecFieldDef) => string;
  /** 칸 설명 (없으면 빈 문자열) — 칸 아래 줄이 아니라 툴팁으로 선다(#212 리뷰 R5). */
  getHelp: (field: SpecFieldDef) => string;
  /** enum 선택지 라벨. */
  getOptionLabel: (field: SpecFieldDef, option: string) => ReactNode;
  /**
   * `grid` = 폼(다이얼로그 · 편집 카드 — 숫자 2열). `row` = 속성 카드 행(라벨 왼쪽 · 값 오른쪽, 규칙 36).
   */
  layout?: 'grid' | 'row';
  /** enum 에 빈 선택지(「—」)를 둔다 — 값이 없어도 되는 칸(개체 속성 = 타입 값의 덮어쓰기). */
  emptyOption?: ReactNode;
}

/** 칸 설명 툴팁 — 설명이 없으면 감싸지 않는다. 포커스로는 뜨지 않는다(입력 중 라벨을 가리지 않게). */
function Help({ title, children }: { title: string; children: ReactElement }) {
  if (!title) return children;
  return (
    <Tooltip title={title} placement="top-start" enterDelay={400} describeChild disableFocusListener>
      {children}
    </Tooltip>
  );
}

/**
 * JSON Schema 유래 동적 폼 필드 (TASK-058C).
 *
 * 시각 기준 = Claude Design `DynamicPropertiesForm.dc.html`(J3 시안):
 * 숫자 = 단위 어도먼트 입력(2열), enum = 셀렉트, boolean = 스위치 행(라벨 왼쪽 · 스위치 오른쪽).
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
  layout = 'grid',
  emptyOption,
}: SchemaFieldsProps<T>) {
  const row = layout === 'row';
  const rendered = fields.map((field) => {
    const name = `${namePrefix}.${field.key}` as Path<T>;
    const label = getLabel(field);
    const help = getHelp(field);
    const control_ = (
      <Controller
        name={name}
        control={control}
        render={({ field: rhf, fieldState }) => {
          if (field.kind === 'boolean') {
            const toggle = (
              <Switch
                checked={rhf.value === true}
                onChange={(_, v) => rhf.onChange(v)}
                slotProps={row ? { input: { 'aria-label': label } } : undefined}
              />
            );
            // 폼에서는 테마 스위치 행(라벨 왼쪽 · 스위치 오른쪽, 전폭)을 받는다 — Grid 안 inline-flex 로 붙지 않게(F4).
            return row ? toggle : (
              <Help title={help}>
                <FormControlLabel control={toggle} label={label} sx={{ width: '100%', mx: 0 }} />
              </Help>
            );
          }
          if (field.kind === 'enum') {
            const options = field.options ?? [];
            // 저장값이 선택지 밖이어도(레거시/API 유래) 보이고 유지되게 덧붙인다.
            const current = typeof rhf.value === 'string' ? rhf.value : '';
            const withCurrent =
              current && !options.includes(current) ? [...options, current] : options;
            return (
              <Help title={row ? '' : help}>
                <TextField
                  {...rhf}
                  select
                  fullWidth
                  label={row ? undefined : label}
                  required={field.required}
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                  sx={row ? COMBO_CHEVRON_LEFT_SX : undefined}
                  slotProps={
                    row
                      ? { select: { displayEmpty: true, SelectDisplayProps: { 'aria-label': label } as object } }
                      : undefined
                  }
                >
                  {emptyOption !== undefined && <MenuItem value="">{emptyOption}</MenuItem>}
                  {withCurrent.map((option) => (
                    <MenuItem key={option} value={option}>
                      {getOptionLabel(field, option)}
                    </MenuItem>
                  ))}
                </TextField>
              </Help>
            );
          }
          return (
            <Help title={row ? '' : help}>
              <TextField
                {...rhf}
                fullWidth
                label={row ? undefined : label}
                required={field.required}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
                slotProps={{
                  htmlInput: row ? { ...RIGHT_INPUT.htmlInput, 'aria-label': label } : undefined,
                  input: {
                    inputMode: field.kind === 'number' ? 'decimal' : undefined,
                    endAdornment: field.unit ? unitAdornment(field.unit) : undefined,
                  },
                }}
              />
            </Help>
          );
        }}
      />
    );
    if (row) {
      return (
        <CardRow
          key={field.key}
          label={
            <Help title={help}>
              <span>{label}</span>
            </Help>
          }
        >
          {control_}
        </CardRow>
      );
    }
    // 시안 J3: 숫자 필드는 2열 그리드, 셀렉트/스위치는 전폭.
    return (
      <Grid key={field.key} size={field.kind === 'number' ? { xs: 12, sm: 6 } : { xs: 12 }}>
        {control_}
      </Grid>
    );
  });
  return row ? (
    <Stack spacing={0.25}>{rendered}</Stack>
  ) : (
    <Grid container spacing={2}>
      {rendered}
    </Grid>
  );
}
