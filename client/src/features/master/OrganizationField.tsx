import { MenuItem, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { COMBO_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import { activeOrganizations, type Organization } from './useOrganizations';

/**
 * 조직 라벨 표시·선택 공통 표면 (ADR-030).
 *
 * 조직은 아홉 화면에 같은 모양으로 붙는다. 뷰마다 셀렉트를 따로 쓰면 라벨 문구와
 * "미지정" 표기가 반드시 갈리므로(#109 `EmptyState`·#110 `MasterDetailShell` 과
 * 같은 이유) 한 곳에서 세운다.
 */

interface OrganizationSelectProps {
  organizations: Organization[];
  value: string | null | undefined;
  onChange: (value: string | null) => void;
  /** 사용자 폼만 필수 — DB 는 nullable 이고 이건 운영 정책이다. */
  required?: boolean;
  disabled?: boolean;
  error?: boolean;
  helperText?: string;
  /**
   * 속성 행(`CardRow`) 안 — 행이 이미 라벨을 들므로 떠 있는 라벨을 걷고(이름은 `aria-label`),
   * 콤보는 행의 다른 값처럼 오른쪽 끝을 맞춘다(규칙 36).
   */
  inRow?: boolean;
}

/**
 * 폼용 조직 선택.
 *
 * 선택지는 활성 조직 + **현재 값**이다: 비활성 조직이 붙은 데이터를 편집할 때
 * 그 항목이 사라지면 저장이 곧 의도치 않은 라벨 제거가 된다.
 */
export function OrganizationSelect({
  organizations,
  value,
  onChange,
  required,
  disabled,
  error,
  helperText,
  inRow,
}: OrganizationSelectProps) {
  const { t } = useTranslation('solution');
  const options = activeOrganizations(organizations, value);

  return (
    <TextField
      select
      fullWidth
      size="small"
      label={inRow ? undefined : t('organizations.field.label')}
      sx={inRow ? COMBO_CHEVRON_LEFT_SX : undefined}
      slotProps={
        inRow
          ? { select: { displayEmpty: true, inputProps: { 'aria-label': t('organizations.field.label') } } }
          : undefined
      }
      required={required}
      disabled={disabled}
      error={error}
      helperText={helperText}
      value={value ?? ''}
      onChange={(e) => onChange(e.target.value === '' ? null : e.target.value)}
    >
      {/* 필수일 때도 빈 항목을 남긴다 — 없으면 첫 조직이 자동 선택된 것처럼
          보여 사용자가 고르지 않은 값이 저장된다. 필수는 검증이 말한다. */}
      <MenuItem value="">{t('organizations.field.unassigned')}</MenuItem>
      {options.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
          {org.state === 'Inactive' ? ` (${t('organizations.states.Inactive')})` : ''}
        </MenuItem>
      ))}
    </TextField>
  );
}

interface OrganizationFilterProps {
  organizations: Organization[];
  value: string;
  onChange: (value: string) => void;
  label?: string;
}

/**
 * 목록 툴바용 조직 필터.
 *
 * 선택기와 달리 **비활성도 전부** 보여 준다 — 은퇴한 조직에 붙은 데이터를
 * 찾아보는 것이야말로 정리 작업의 출발점이다.
 */
export function OrganizationFilter({
  organizations,
  value,
  onChange,
  label,
}: OrganizationFilterProps) {
  const { t } = useTranslation('solution');
  return (
    <TextField
      select
      size="small"
      sx={{ minWidth: 180 }}
      label={label ?? t('organizations.field.label')}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    >
      <MenuItem value="">{t('organizations.filter.all')}</MenuItem>
      {organizations.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
        </MenuItem>
      ))}
    </TextField>
  );
}

interface ManufacturerSelectProps {
  organizations: Organization[];
  value: string | null | undefined;
  onChange: (value: string | null) => void;
  required?: boolean;
  disabled?: boolean;
  error?: boolean;
  helperText?: string;
}

/**
 * 폼용 **제조사** 선택 (ADR-030 Amendment 1).
 *
 * 같은 명부를 가리키는 두 번째 역할이다 — 조직은 *"누가 갖고 있나"*, 제조사는
 * *"누가 만들었나"*. 그래서 목록을 거르지 않는다: **같은 회사가 둘을 겸할 수 있다**
 * (벤더가 자기 시설 로봇을 소유하면 양쪽에 선다).
 *
 * 선택지 규칙은 조직과 같다 — 활성 + **현재 값**. 은퇴한 제조사가 붙은 카탈로그를
 * 편집할 때 그 항목이 사라지면 저장이 곧 제조사 삭제가 된다.
 */
export function ManufacturerSelect({
  organizations,
  value,
  onChange,
  required,
  disabled,
  error,
  helperText,
}: ManufacturerSelectProps) {
  const { t } = useTranslation('solution');
  const options = activeOrganizations(organizations, value);

  return (
    <TextField
      select
      fullWidth
      size="small"
      label={t('organizations.field.manufacturerLabel')}
      required={required}
      disabled={disabled}
      error={error}
      helperText={helperText}
      value={value ?? ''}
      onChange={(e) => onChange(e.target.value === '' ? null : e.target.value)}
    >
      <MenuItem value="">{t('organizations.field.manufacturerUnassigned')}</MenuItem>
      {options.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
          {org.state === 'Inactive' ? ` (${t('organizations.states.Inactive')})` : ''}
        </MenuItem>
      ))}
    </TextField>
  );
}

interface ManufacturerFilterProps {
  organizations: Organization[];
  value: string;
  onChange: (value: string) => void;
}

/** 목록 툴바용 제조사 필터. 조직 필터와 같이 **비활성도 전부** 보여 준다. */
export function ManufacturerFilter({
  organizations,
  value,
  onChange,
}: ManufacturerFilterProps) {
  const { t } = useTranslation('solution');
  return (
    <TextField
      select
      size="small"
      sx={{ minWidth: 180 }}
      label={t('organizations.field.manufacturerLabel')}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    >
      <MenuItem value="">{t('organizations.filter.allManufacturers')}</MenuItem>
      {organizations.map((org) => (
        <MenuItem key={org.id} value={org.id}>
          {org.name}
        </MenuItem>
      ))}
    </TextField>
  );
}
