import { useMemo } from 'react';
import { CssBaseline } from '@mui/material';
import { ThemeProvider, createTheme } from '@mui/material/styles';
import { koKR, enUS, zhCN, type Localization } from '@mui/material/locale';
import { Provider } from 'react-redux';
import { useTranslation } from 'react-i18next';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import baseTheme from './theme/theme';
import { store } from './app/store';
import type { SupportedLanguage } from './i18n';
import FleetView from './features/fleet/FleetView';

/** 언어별 MUI 컴포넌트 로케일 (ui_spec §7.2 — i18n 과 동시 전환). */
const MUI_LOCALES: Record<SupportedLanguage, Localization> = {
  ko: koKR,
  en: enUS,
  zh: zhCN,
};

/**
 * 라우팅 + 테마 — 현재 언어에 맞춰 MUI 로케일을 테마에 병합한다.
 * Redux Provider 하위, i18n 초기화 이후에 렌더된다.
 */
function AppRoutes() {
  const { i18n } = useTranslation();
  const lang = (i18n.resolvedLanguage ?? 'ko') as SupportedLanguage;
  const theme = useMemo(() => createTheme(baseTheme, MUI_LOCALES[lang] ?? koKR), [lang]);

  return (
    <ThemeProvider theme={theme}>
      <CssBaseline />
      <BrowserRouter>
        <Routes>
          <Route path="/fleet" element={<FleetView />} />
          <Route path="*" element={<Navigate to="/fleet" replace />} />
        </Routes>
      </BrowserRouter>
    </ThemeProvider>
  );
}

/**
 * App shell — Redux Provider + i18n 인지 테마/라우터 (ui_spec §2.1).
 * Slice 0: 단일 관제 라우트만. AppBar/SideNav/기타 뷰는 후속 슬라이스.
 */
function App() {
  return (
    <Provider store={store}>
      <AppRoutes />
    </Provider>
  );
}

export default App;
