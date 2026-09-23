import { useState } from 'react';
import { Button, Menu, MenuItem, Tooltip } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Language as LanguageIcon } from './icons';
import { LANGUAGE_LABELS, SUPPORTED_LANGUAGES, type SupportedLanguage } from '../i18n';
import { fs } from '../theme/tokens';

/**
 * 언어 전환기 (ui_spec §7.2) — 한/영/중. i18n.changeLanguage 호출로 전체 UI 즉시 전환.
 * MUI 컴포넌트 로케일도 App 의 테마에서 현재 언어에 맞춰 함께 전환된다.
 *
 * 앱바 한 칸 = 지구본 + 현재 언어 코드(시안 `AppShell`) — 누르면 세 언어 메뉴가 열린다.
 */
export default function LanguageSwitcher() {
  const { i18n, t } = useTranslation();
  const current = (i18n.resolvedLanguage ?? 'ko') as SupportedLanguage;
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);

  return (
    <>
      <Tooltip title={t('language')}>
        <Button
          color="inherit"
          startIcon={<LanguageIcon sx={{ fontSize: '18px !important' }} />}
          aria-label={`${t('language')} — ${LANGUAGE_LABELS[current]}`}
          aria-haspopup="menu"
          onClick={(e) => setAnchor(e.currentTarget)}
          sx={{ minWidth: 0, px: 1, color: 'text.secondary', fontSize: fs.label, fontWeight: 600 }}
        >
          {current.toUpperCase()}
        </Button>
      </Tooltip>
      <Menu anchorEl={anchor} open={anchor !== null} onClose={() => setAnchor(null)}>
        {SUPPORTED_LANGUAGES.map((lng) => (
          <MenuItem
            key={lng}
            selected={lng === current}
            onClick={() => {
              setAnchor(null);
              void i18n.changeLanguage(lng);
            }}
          >
            {LANGUAGE_LABELS[lng]}
          </MenuItem>
        ))}
      </Menu>
    </>
  );
}
