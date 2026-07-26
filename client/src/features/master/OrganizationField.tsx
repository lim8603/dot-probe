import { MenuItem, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';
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
}: OrganizationSelectProps) {
  const { t } = useTranslation('solution');
  const options = activeOrganizations(organizations, value);

  return (
    <TextField
      select
      fullWidth
      size="small"
      label={t('organizations.field.label')}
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
