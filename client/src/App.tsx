import { Suspense, lazy, useMemo } from 'react';
import { CssBaseline } from '@mui/material';
import { ThemeProvider } from '@mui/material/styles';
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
import AnalysisView from './features/analysis/AnalysisView';
import EquipmentsView from './features/master/EquipmentsView';
import ProtocolsView from './features/master/ProtocolsView';
import UsersView from './features/master/UsersView';
import SoftwareView from './features/master/SoftwareView';
import RobotsView from './features/master/RobotsView';
import PayloadsView from './features/master/PayloadsView';
import PayloadTagsView from './features/master/PayloadTagsView';
import OrganizationsView from './features/master/OrganizationsView';
import WorkInstructionsView from './features/master/WorkInstructionsView';
import BackgroundsView from './features/master/BackgroundsView';
import JobTemplatesView from './features/master/JobTemplatesView';
import SolutionsView from './features/solution/SolutionsView';
import OrderSimulationView from './features/simulation/OrderSimulationView';
import FleetPairsView from './features/settings/FleetPairsView';
import SettingsView from './features/settings/SettingsView';
// Only the editors use OpenLayers; loading these routes lazily keeps the map engine out of
// the monitoring and master data bundles.
const LayoutEditorView = lazy(() => import('./features/layout/LayoutEditorView'));
const BackgroundEditorView = lazy(() => import('./features/background/BackgroundEditorView'));

/**
 * Routes and theme. The theme follows the current language (MUI locale) and theme mode
 * (light/dark). Renders inside the Redux Provider, after i18n has initialised.
 */
function AppRoutes() {
  const { i18n } = useTranslation();
  const lang = (i18n.resolvedLanguage ?? 'ko') as SupportedLanguage;
  const themeMode = useAppSelector((s) => s.ui.themeMode);
  const theme = useMemo(
    () => createAppTheme(themeMode, lang),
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
              {/* Operation */}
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
                    <AnalysisView />
                  </ProtectedRoute>
                }
              />
              {/*
               * Solutions: list and detail on one page. The URL carries the selected solution, so links
               * from reference tables and robot instances and the redirect after a copy land on this screen.
               */}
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
              {/* Layout editor. Opens with read access; editing and saving need solution:write. */}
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
              {/* Simulation. The only section not readable by every role, because fault injection lives here. */}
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
              {/* Master data under /master/*. */}
              <Route
                path="master/equipments"
                element={
                  <ProtectedRoute permission="solution:read">
                    <EquipmentsView />
                  </ProtectedRoute>
                }
              />
              {/* Master data write access is gated inside each view with solution:write. */}
              <Route
                path="master/protocols"
                element={
                  <ProtectedRoute permission="solution:read">
                    <ProtocolsView />
                  </ProtectedRoute>
                }
              />
              {/* Users: readable by every role; writing needs users:manage, gated inside the view. */}
              <Route
                path="master/users"
                element={
                  <ProtectedRoute permission="solution:read">
                    <UsersView />
                  </ProtectedRoute>
                }
              />
              {/*
               * Software: families, releases and installations. The path keeps its old `sw-packages` name
               * because navigation, breadcrumbs and E2E specs already point at it.
               */}
              <Route
                path="master/sw-packages"
                element={
                  <ProtectedRoute permission="solution:read">
                    <SoftwareView />
                  </ProtectedRoute>
                }
              />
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
              <Route
                path="master/payload-tags"
                element={
                  <ProtectedRoute permission="solution:read">
                    <PayloadTagsView />
                  </ProtectedRoute>
                }
              />
              <Route
                path="master/organizations"
                element={
                  <ProtectedRoute permission="solution:read">
                    <OrganizationsView />
                  </ProtectedRoute>
                }
              />
              <Route
                path="master/work-instructions"
                element={
                  <ProtectedRoute permission="solution:read">
                    <WorkInstructionsView />
                  </ProtectedRoute>
                }
              />
              <Route
                path="master/backgrounds"
                element={
                  <ProtectedRoute permission="solution:read">
                    <BackgroundsView />
                  </ProtectedRoute>
                }
              />
              {/*
               * Background editor: a full-screen page that replaces the backgrounds page. Opens with read
               * access; only saving writes. See ADR-064.
               */}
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
              {/* Job templates, including the mission skeleton editor. See ADR-021. */}
              <Route
                path="master/job-templates"
                element={
                  <ProtectedRoute permission="solution:read">
                    <JobTemplatesView />
                  </ProtectedRoute>
                }
              />
              <Route path="settings" element={<SettingsView />} />
              <Route
                path="fleet-pairs"
                element={
                  <ProtectedRoute permission="solution:read">
                    <FleetPairsView />
                  </ProtectedRoute>
                }
              />
            </Route>
            <Route path="*" element={<Navigate to="/fleet" replace />} />
          </Routes>
        </BrowserRouter>
      </ErrorBoundary>
      <NotificationHost />
    </ThemeProvider>
  );
}

/** App root: the Redux Provider around the themed router. */
function App() {
  return (
    <Provider store={store}>
      <AppRoutes />
    </Provider>
  );
}

export default App;
