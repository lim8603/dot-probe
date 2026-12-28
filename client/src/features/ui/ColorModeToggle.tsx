import { IconButton, Tooltip } from '@mui/material';
import { DarkMode as DarkModeIcon, LightMode as LightModeIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { themeModeToggled } from './uiSlice';

/** Light/dark mode toggle for the AppBar. */
export default function ColorModeToggle() {
  const { t } = useTranslation();
  const mode = useAppSelector((s) => s.ui.themeMode);
  const dispatch = useAppDispatch();
  const isDark = mode === 'dark';

  return (
    <Tooltip title={isDark ? t('theme.toggleLight') : t('theme.toggleDark')}>
      <IconButton
        color="inherit"
        onClick={() => dispatch(themeModeToggled())}
        aria-label={isDark ? t('theme.toggleLight') : t('theme.toggleDark')}
      >
        {isDark ? <LightModeIcon /> : <DarkModeIcon />}
      </IconButton>
    </Tooltip>
  );
}
