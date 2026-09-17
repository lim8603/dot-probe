import { Suspense, lazy, useMemo } from 'react';
import { CssBaseline } from '@mui/material';
import { ThemeProvider } from '@mui/material/styles';
import { koKR, enUS, zhCN, type Localization } from '@mui/material/locale';
import { Provider } from 'react-redux';
import { useTranslation } from 'react-i18next';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import { createAppTheme } from './theme/theme';
import { store } from './app/store';
import { useAppSelector } from './app/hooks';
import type { SupportedLanguage } from './i18n';
import ErrorBoundary from './components/ErrorBoundary';
import AppShell from './components/layout/AppShell';
import PlaceholderView from './components/PlaceholderView';
import NotificationHost from './features/ui/NotificationHost';
import LoginPage from './features/auth/LoginPage';
import ProtectedRoute from './features/auth/ProtectedRoute';
import FleetView from './features/fleet/FleetView';
import EquipmentsView from './features/master/EquipmentsView';
import ProtocolsView from './features/master/ProtocolsView';
import UsersView from './features/master/UsersView';
import SoftwareView from './features/master/SoftwareView';
import RobotsView from './features/master/RobotsView';
import PayloadsView from './features/master/PayloadsView';
import OrganizationsView from './features/master/OrganizationsView';
import WorkInstructionsView from './features/master/WorkInstructionsView';
import BackgroundsView from './features/master/BackgroundsView';
import JobTemplatesView from './features/master/JobTemplatesView';
import SolutionsView from './features/solution/SolutionsView';
import OrderSimulationView from './features/simulation/OrderSimulationView';
import SettingsView from './features/settings/SettingsView';
// 편집기만 OpenLayers 를 쓴다 — 관제/기준정보 화면이 지도 엔진을 지고 다니지
// 않도록 이 라우트만 분리 로드한다.
const LayoutEditorView = lazy(() => import('./features/layout/LayoutEditorView'));
const BackgroundEditorView = lazy(() => import('./features/background/BackgroundEditorView'));

/** 언어별 MUI 컴포넌트 로케일 (ui_spec §7.2 — i18n 과 동시 전환). */
const MUI_LOCALES: Record<SupportedLanguage, Localization> = {
  ko: koKR,
  en: enUS,
  zh: zhCN,
};

/**
 * 라우팅 + 테마 — 현재 언어(MUI 로케일)와 테마 모드(light/dark)를 반영해 테마를 생성한다.
 * Redux Provider 하위, i18n 초기화 이후에 렌더된다.
 */
function AppRoutes() {
  const { i18n } = useTranslation();
  const lang = (i18n.resolvedLanguage ?? 'ko') as SupportedLanguage;
  const themeMode = useAppSelector((s) => s.ui.themeMode);
  const theme = useMemo(
    () => createAppTheme(themeMode, MUI_LOCALES[lang] ?? koKR),
    [themeMode, lang],
  );

  return (
    <ThemeProvider theme={theme}>
      <CssBaseline />
      <ErrorBoundary>
        <BrowserRouter>
          <Routes>
            <Route path="/login" element={<LoginPage />} />
            <Route element={<AppShell />}>
              <Route index element={<Navigate to="/fleet" replace />} />
              {/* 운영 (ia_map §3) */}
              <Route
                path="fleet"
                element={
                  <ProtectedRoute permission="fleet:read">
                    <FleetView />
                  </ProtectedRoute>
                }
              />
              <Route
                path="rules"
                element={
                  <ProtectedRoute permission="solution:read">
                    <PlaceholderView titleKey="nav.rules" />
                  </ProtectedRoute>
                }
              />
              <Route
                path="analysis"
                element={
                  <ProtectedRoute permission="analysis:read">
                    <PlaceholderView titleKey="nav.analysis" />
                  </ProtectedRoute>
                }
              />
              {/* 솔루션 — 목록과 상세가 한 페이지(TASK-178 S1). 고른 솔루션은 주소가
                  든다: 참조표 · 로봇 개체의 링크와 복사 뒤 이동이 같은 화면에 닿는다. */}
              {(['solutions', 'solutions/:id'] as const).map((path) => (
                <Route
                  key={path}
                  path={path}
                  element={
                    <ProtectedRoute permission="solution:read">
                      <SolutionsView />
                    </ProtectedRoute>
                  }
                />
              ))}
              {/* 레이아웃 편집기 (TASK-059, ADR-020 합성). 진입은 read —
                  편집·저장만 solution:write 로 잠긴다 (ia_map RBAC). */}
              <Route
                path="solutions/:id/layout"
                element={
                  <ProtectedRoute permission="solution:read">
                    <Suspense fallback={null}>
                      <LayoutEditorView />
                    </Suspense>
                  </ProtectedRoute>
                }
              />
              {(['compare', 'deploy'] as const).map((sub) => (
                <Route
                  key={sub}
                  path={`solutions/${sub}`}
                  element={
                    <ProtectedRoute permission="solution:read">
                      <PlaceholderView titleKey={`nav.page.${sub}`} />
                    </ProtectedRoute>
                  }
                />
              ))}
              {/* 시뮬레이션 (ia_map §1 — 네 번째 접근모드, TASK-066 ②-a).
                  이 섹션만 조회가 전 역할이 아니다 — 결함 주입이 여기 산다. */}
              <Route
                path="simulation/orders"
                element={
                  <ProtectedRoute permission="simulation:read">
                    <OrderSimulationView />
                  </ProtectedRoute>
                }
              />
              <Route
                path="simulation/robots"
                element={
                  <ProtectedRoute permission="simulation:read">
                    <PlaceholderView titleKey="nav.robotSim" />
                  </ProtectedRoute>
                }
              />
              <Route
                path="simulation/environment"
                element={
                  <ProtectedRoute permission="simulation:read">
                    <PlaceholderView titleKey="nav.environment" />
                  </ProtectedRoute>
                }
              />
              {/* 기준정보 — /master/* (IA-Q4 확정). 설비 = 공통 프레임 레퍼런스(058A). */}
              <Route
                path="master/equipments"
                element={
                  <ProtectedRoute permission="solution:read">
                    <EquipmentsView />
                  </ProtectedRoute>
                }
              />
              {/* 규약 (ADR-063) — 기준정보 쓰기 티어는 뷰 내부에서 solution:write 로 게이팅. */}
              <Route
                path="master/protocols"
                element={
                  <ProtectedRoute permission="solution:read">
                    <ProtocolsView />
                  </ProtectedRoute>
                }
              />
              {/* 사용자 — 조회는 전 역할, 쓰기는 users:manage 로 뷰 내부 게이팅(TASK-058B). */}
              <Route
                path="master/users"
                element={
                  <ProtectedRoute permission="solution:read">
                    <UsersView />
                  </ProtectedRoute>
                }
              />
              {/* 소프트웨어 — 계열 · 릴리즈 · 설치본 3탭 (TASK-160 슬라이스 2).
                  경로는 그대로 둔다: navConfig·Breadcrumb·E2E 가 이미 가리키고
                  있고, 이 화면의 이름은 여전히 「소프트웨어」다. */}
              <Route
                path="master/sw-packages"
                element={
                  <ProtectedRoute permission="solution:read">
                    <SoftwareView />
                  </ProtectedRoute>
                }
              />
              {/* 로봇·운반물 — Pattern B 레퍼런스+인스턴스 2-tier (TASK-058D). */}
              <Route
                path="master/robots"
                element={
                  <ProtectedRoute permission="solution:read">
                    <RobotsView />
                  </ProtectedRoute>
                }
              />
              <Route
                path="master/payloads"
                element={
                  <ProtectedRoute permission="solution:read">
                    <PayloadsView />
                  </ProtectedRoute>
                }
              />
              {/* 조직 — 용도 중립 그룹 라벨, Pattern A 단일 마스터 (TASK-155). */}
              <Route
                path="master/organizations"
                element={
                  <ProtectedRoute permission="solution:read">
                    <OrganizationsView />
                  </ProtectedRoute>
                }
              />
              {/* 작업지시서 — 마스터-디테일 + 승인 워크플로우 + 리치 스텝 (TASK-137). */}
              <Route
                path="master/work-instructions"
                element={
                  <ProtectedRoute permission="solution:read">
                    <WorkInstructionsView />
                  </ProtectedRoute>
                }
              />
              {/* 배경(Map) — Pattern A 카탈로그 + 버전 계보 (TASK-137 후속 잔여). */}
              <Route
                path="master/backgrounds"
                element={
                  <ProtectedRoute permission="solution:read">
                    <BackgroundsView />
                  </ProtectedRoute>
                }
              />
              {/* 배경 편집기 — 배경 페이지를 교체하는 전면 화면(TASK-175 · ADR-064). 읽기로 열리고 저장만 쓰기다. */}
              <Route
                path="master/backgrounds/:id/editor"
                element={
                  <ProtectedRoute permission="solution:read">
                    <Suspense fallback={null}>
                      <BackgroundEditorView />
                    </Suspense>
                  </ProtectedRoute>
                }
              />
              {/* 작업양식(JobTemplate) — Pattern A + 임무 골격 편집 (ADR-021, TASK-137 후속 잔여). */}
              <Route
                path="master/job-templates"
                element={
                  <ProtectedRoute permission="solution:read">
                    <JobTemplatesView />
                  </ProtectedRoute>
                }
              />
              <Route path="settings" element={<SettingsView />} />
            </Route>
            <Route path="*" element={<Navigate to="/fleet" replace />} />
          </Routes>
        </BrowserRouter>
      </ErrorBoundary>
      <NotificationHost />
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
