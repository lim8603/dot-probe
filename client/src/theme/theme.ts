import { createTheme, type Theme } from '@mui/material/styles';
import type { PaletteMode } from '@mui/material';
import type { Localization } from '@mui/material/locale';
// Registers MuiDataGrid in the MUI theme `components` type (module augmentation).
import type {} from '@mui/x-data-grid/themeAugmentation';

/**
 * Light/Dark 모드 지원. 모드/로케일은 App 에서 주입한다(ui slice themeMode + i18n).
 */
function themeOptions(mode: PaletteMode) {
  const isDark = mode === 'dark';
  return {
    palette: {
      mode,
      primary: { main: '#1565C0', light: '#42A5F5', dark: '#0D47A1' }, // 진한 블루 — 산업용 관제 톤
      secondary: { main: '#00897B', light: '#4DB6AC', dark: '#00695C' }, // 틸 — 상태/보조 액션
      error: { main: '#D32F2F' }, // E-Stop, 알람 Critical
      warning: { main: '#F57C00' }, // 알람 Warning
      success: { main: '#2E7D32' }, // 정상 상태
      background: isDark
        ? { default: '#121212', paper: '#1E1E1E' }
        : { default: '#F5F5F5', paper: '#FFFFFF' },
    },
    typography: {
      fontFamily: ['"Pretendard"', '"Roboto"', '"Helvetica Neue"', 'Arial', 'sans-serif'].join(','),
      h6: { fontWeight: 600 },
    },
    components: {
      MuiAppBar: { defaultProps: { elevation: 1 } },
      MuiButton: {
        defaultProps: { disableElevation: true },
        styleOverrides: { root: { textTransform: 'none' as const } }, // 버튼 대문자 변환 비활성화
      },
      MuiDataGrid: { defaultProps: { density: 'compact' as const } },
    },
  };
}

/** 모드(+선택적 MUI 로케일)로 테마 생성. */
export function createAppTheme(mode: PaletteMode, locale?: Localization): Theme {
  const options = themeOptions(mode);
  return locale ? createTheme(options, locale) : createTheme(options);
}

/** 기본 라이트 테마 — Storybook 등 하위호환용. */
const probeTheme = createAppTheme('light');
export default probeTheme;
