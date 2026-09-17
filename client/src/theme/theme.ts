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
      // 가변 폰트 패키지의 family 명은 "Pretendard Variable" — main.tsx 가 로드한다.
      fontFamily: [
        '"Pretendard Variable"',
        '"Pretendard"',
        '"Roboto"',
        '"Helvetica Neue"',
        'Arial',
        'sans-serif',
      ].join(','),
      h6: { fontWeight: 600 },
    },
    components: {
      // Chrome paints autofilled inputs with its own blue background, which
      // bleeds into the outlined label's notch and makes the floated label read
      // as overlapping the field (it is not a code regression — it appears once
      // the browser has saved credentials). Repaint the autofill fill with a
      // themed neutral so the label stays legible in both light and dark.
      MuiCssBaseline: {
        styleOverrides: (t: Theme) => ({
          'input:-webkit-autofill, input:-webkit-autofill:hover, input:-webkit-autofill:focus, input:-webkit-autofill:active':
            {
              WebkitBoxShadow: `0 0 0 100px ${t.palette.background.paper} inset`,
              WebkitTextFillColor: t.palette.text.primary,
              caretColor: t.palette.text.primary,
              // Chrome re-applies the yellow/blue fill on an internal timer; a
              // very long transition keeps our inset shadow winning.
              transition: 'background-color 9999s ease-out 0s',
            },
        }),
      },
      MuiAppBar: { defaultProps: { elevation: 1 } },
      MuiButton: {
        defaultProps: { disableElevation: true },
        styleOverrides: { root: { textTransform: 'none' as const } }, // 버튼 대문자 변환 비활성화
        // 기준정보 색 규칙 「회색 외곽선 = 보조 액션」(「편집」 「취소」 「교체」) — 머리의 글자 버튼은
        // `variant="outlined" color="inherit"` 하나로 세운다. 파랑 외곽선은 주 액션(채운 primary)과 헷갈린다.
        variants: [
          {
            props: { variant: 'outlined' as const, color: 'inherit' as const },
            style: ({ theme }: { theme: Theme }) => ({
              color: theme.palette.text.secondary,
              borderColor: theme.palette.divider,
              '&:hover': { borderColor: theme.palette.text.secondary, backgroundColor: theme.palette.action.hover },
            }),
          },
        ],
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
