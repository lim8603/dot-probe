import { useState } from 'react';
import { Button, Menu, MenuItem, Tooltip } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Language as LanguageIcon } from './icons';
import { LANGUAGE_LABELS, SUPPORTED_LANGUAGES, type SupportedLanguage } from '../i18n';
import { fs } from '../theme/tokens';

/**
 * Language switcher for Korean, English and Chinese. `i18n.changeLanguage` switches the whole
 * UI at once; the MUI component locale follows through the theme App builds for the current
 * language.
 *
 * One app bar slot: a globe and the current language code, opening a menu of the three
 * languages.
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
