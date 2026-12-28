import { useState } from 'react';
import { Button, Menu, MenuItem, Tooltip } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Language as LanguageIcon } from './icons';
import { LANGUAGE_LABELS, SUPPORTED_LANGUAGES, type SupportedLanguage } from '../i18n';
import { fs } from '../theme/tokens';
import { apiClient } from '../api/client';
import { useAppDispatch, useAppSelector } from '../app/hooks';
import { languageChosen } from '../features/auth/authSlice';

/**
 * Language switcher for Korean, English and Chinese. `i18n.changeLanguage` switches the whole
 * UI at once; the MUI component locale follows through the theme App builds for the current
 * language.
 *
 * One slot, the same in the app bar and on the screens open before signing in: a globe and the
 * current language code, opening a menu of the three languages.
 */
export default function LanguageSwitcher() {
  const { i18n, t } = useTranslation();
  const current = (i18n.resolvedLanguage ?? 'ko') as SupportedLanguage;
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const dispatch = useAppDispatch();
  const signedIn = useAppSelector((state) => state.auth.token !== null);

  /**
   * Switches the screen now and keeps the pick: on the person's record for the next sign-in, or in
   * this browser when nobody is signed in.
   */
  function choose(lng: SupportedLanguage) {
    void i18n.changeLanguage(lng);
    dispatch(languageChosen(lng));
    // Best effort: a failed save only means the next sign-in opens in the previous language.
    if (signedIn) void apiClient.put('/auth/me/language', { language: lng }).catch(() => undefined);
  }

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
              choose(lng);
            }}
          >
            {LANGUAGE_LABELS[lng]}
          </MenuItem>
        ))}
      </Menu>
    </>
  );
}
