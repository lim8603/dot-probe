import { createTheme } from '@mui/material/styles';
// Registers MuiDataGrid in the MUI theme `components` type (module augmentation).
import type {} from '@mui/x-data-grid/themeAugmentation';

/**
 * Probe MUI Theme
 * - Material Design 3 기반
 * - Dark/Light 모드 지원 (기본: Light)
 */
const probeTheme = createTheme({
  palette: {
    mode: 'light',
    primary: {
      main: '#1565C0', // 진한 블루 — 산업용 관제 시스템 톤
      light: '#42A5F5',
      dark: '#0D47A1',
    },
    secondary: {
      main: '#00897B', // 틸 — 상태 표시, 보조 액션
      light: '#4DB6AC',
      dark: '#00695C',
    },
    error: {
      main: '#D32F2F', // E-Stop, 알람 Critical
    },
    warning: {
      main: '#F57C00', // 알람 Warning
    },
    success: {
      main: '#2E7D32', // 정상 상태
    },
    background: {
      default: '#F5F5F5',
      paper: '#FFFFFF',
    },
  },
  typography: {
    fontFamily: [
      '"Pretendard"',
      '"Roboto"',
      '"Helvetica Neue"',
      'Arial',
      'sans-serif',
    ].join(','),
    h6: {
      fontWeight: 600,
    },
  },
  components: {
    MuiAppBar: {
      defaultProps: {
        elevation: 1,
      },
    },
    MuiButton: {
      defaultProps: {
        disableElevation: true,
      },
      styleOverrides: {
        root: {
          textTransform: 'none', // 버튼 대문자 변환 비활성화
        },
      },
    },
    MuiDataGrid: {
      defaultProps: {
        density: 'compact',
      },
    },
  },
});

export default probeTheme;
