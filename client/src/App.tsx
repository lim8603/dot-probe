import { ThemeProvider, CssBaseline } from '@mui/material';
import { Provider } from 'react-redux';
import { BrowserRouter, Navigate, Route, Routes } from 'react-router-dom';
import probeTheme from './theme/theme';
import { store } from './app/store';
import FleetView from './features/fleet/FleetView';

/**
 * App shell — Redux Provider + Router (ui_spec §2.1).
 * Slice 0: 단일 관제 라우트만. AppBar/SideNav/기타 뷰는 후속 슬라이스.
 */
function App() {
  return (
    <Provider store={store}>
      <ThemeProvider theme={probeTheme}>
        <CssBaseline />
        <BrowserRouter>
          <Routes>
            <Route path="/fleet" element={<FleetView />} />
            <Route path="*" element={<Navigate to="/fleet" replace />} />
          </Routes>
        </BrowserRouter>
      </ThemeProvider>
    </Provider>
  );
}

export default App;
