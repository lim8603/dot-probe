import { ToggleButton, ToggleButtonGroup, Tooltip } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { LANGUAGE_LABELS, SUPPORTED_LANGUAGES, type SupportedLanguage } from '../i18n';

/**
 * 언어 전환기 (ui_spec §7.2) — 한/영/중. i18n.changeLanguage 호출로 전체 UI 즉시 전환.
 * MUI 컴포넌트 로케일도 App 의 테마에서 현재 언어에 맞춰 함께 전환된다.
 */
export default function LanguageSwitcher() {
  const { i18n, t } = useTranslation();
  const current = (i18n.resolvedLanguage ?? 'ko') as SupportedLanguage;

  return (
    <Tooltip title={t('language')}>
      <ToggleButtonGroup
        size="small"
        exclusive
        value={current}
        onChange={(_, next: SupportedLanguage | null) => {
          if (next) void i18n.changeLanguage(next);
        }}
        aria-label={t('language')}
      >
        {SUPPORTED_LANGUAGES.map((lng) => (
          <ToggleButton key={lng} value={lng} sx={{ px: 1, py: 0.25 }} title={LANGUAGE_LABELS[lng]}>
            {lng.toUpperCase()}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
    </Tooltip>
  );
}
