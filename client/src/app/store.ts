import { configureStore, createListenerMiddleware, isAnyOf } from '@reduxjs/toolkit';
import { recoverSession, setAuthTokenProvider, setFleetTokenProvider, setSessionHandlers } from '../api/client';
import fleetReducer from '../features/fleet/fleetSlice';
import uiReducer, {
  NAV_COLLAPSED_KEY,
  NAV_SECTIONS_CLOSED_KEY,
  OPS_PANEL_COLLAPSED_KEY,
  BELL_EXCLUDES_WARNINGS_KEY,
  bellWarningsToggled,
  THEME_MODE_STORAGE_KEY,
  navCollapseToggled,
  navSectionsClosedSet,
  opsPanelCollapseToggled,
  themeModeSet,
  themeModeToggled,
} from '../features/ui/uiSlice';
import authReducer, {
  AUTH_STORAGE_KEY,
  languageChosen,
  loggedOut,
  login,
  refreshSession,
} from '../features/auth/authSlice';
import i18n, { LANGUAGE_STORAGE_KEY, languageTurned, signedOutLanguage } from '../i18n';

/**
 * Redux store.
 *
 * `listenerMiddleware` is the extension point for side effects such as WebSocket feeds,
 * and it also persists the theme mode, panel collapse flags and the auth session to
 * `localStorage`.
 */
const listenerMiddleware = createListenerMiddleware();

export const store = configureStore({
  reducer: {
    fleet: fleetReducer,
    ui: uiReducer,
    auth: authReducer,
  },
  middleware: (getDefaultMiddleware) =>
    getDefaultMiddleware().prepend(listenerMiddleware.middleware),
  // The developer tools extension keeps a history of whole states and serializes each one; at the
  // fleet stream's 5 Hz with a hundred robots that alone fills a tab, so a site build never offers it.
  devTools: import.meta.env.DEV,
});

export type RootState = ReturnType<typeof store.getState>;
export type AppDispatch = typeof store.dispatch;

// Supplies the current access token to the API client, and the fleet's token to the fleet paths.
setAuthTokenProvider(() => store.getState().auth.token);
setFleetTokenProvider(() => store.getState().auth.fleetToken);

// Session expiry: on a 401 the client refreshes once, and if the server refuses, the session is
// closed. Without this an expired session looked like empty lists, e.g. the fleet view
// reported no running live solution while one existed.
setSessionHandlers({
  refresh: async () => {
    const result = await store.dispatch(refreshSession());
    // A rejected thunk carries a plain object; screens word a failure from an `Error`'s message.
    if (refreshSession.rejected.match(result)) throw new Error(result.error.message);
    return result.payload?.token ?? null;
  },
  expire: () => {
    if (store.getState().auth.token !== null) store.dispatch(loggedOut());
  },
});

// A session saved before the fleet had a token of its own refreshes once to get one; without it
// the fleet paths would wait for the access token to expire before showing anything.
if (store.getState().auth.token !== null && store.getState().auth.fleetToken === null) {
  void recoverSession();
}

// Persist the theme mode.
listenerMiddleware.startListening({
  matcher: isAnyOf(themeModeToggled, themeModeSet),
  effect: (_action, api) => {
    const { themeMode } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') localStorage.setItem(THEME_MODE_STORAGE_KEY, themeMode);
  },
});

// Persist the SideNav collapse flag.
listenerMiddleware.startListening({
  actionCreator: navCollapseToggled,
  effect: (_action, api) => {
    const { navCollapsed } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(NAV_COLLAPSED_KEY, String(navCollapsed));
    }
  },
});

// Persist which SideNav sections are folded.
listenerMiddleware.startListening({
  actionCreator: navSectionsClosedSet,
  effect: (_action, api) => {
    const { navSectionsClosed } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(NAV_SECTIONS_CLOSED_KEY, JSON.stringify(navSectionsClosed));
    }
  },
});

// Persist the fleet operations panel collapse flag.
listenerMiddleware.startListening({
  actionCreator: opsPanelCollapseToggled,
  effect: (_action, api) => {
    const { opsPanelCollapsed } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(OPS_PANEL_COLLAPSED_KEY, String(opsPanelCollapsed));
    }
  },
});

// Persist the bell's leave-out-warnings choice.
listenerMiddleware.startListening({
  actionCreator: bellWarningsToggled,
  effect: (_action, api) => {
    const { bellExcludesWarnings } = (api.getState() as RootState).ui;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(BELL_EXCLUDES_WARNINGS_KEY, String(bellExcludesWarnings));
    }
  },
});

// Persist the auth session: saved on login, refresh or a language pick, removed on logout.
listenerMiddleware.startListening({
  matcher: isAnyOf(login.fulfilled, loggedOut, refreshSession.fulfilled, languageChosen),
  effect: (_action, api) => {
    if (typeof localStorage === 'undefined') return;
    const { token, refreshToken, fleetToken, user } = (api.getState() as RootState).auth;
    if (token && user) {
      localStorage.setItem(AUTH_STORAGE_KEY, JSON.stringify({ token, refreshToken, fleetToken, user }));
    } else {
      localStorage.removeItem(AUTH_STORAGE_KEY);
    }
  },
});

// The console speaks the signed-in person's language: a sign-in switches to it, and a saved
// session opens in it. Someone who never chose one goes on in the language they signed in with.
listenerMiddleware.startListening({
  actionCreator: login.fulfilled,
  effect: (action) => {
    const { language } = action.payload.user;
    if (language) void i18n.changeLanguage(language);
  },
});
// It leaves with them, so the next person at this browser finds the sign-in page as it was.
listenerMiddleware.startListening({
  actionCreator: loggedOut,
  effect: () => {
    void i18n.changeLanguage(signedOutLanguage());
  },
});
// A language picked before signing in is this browser's; one picked after is the account's alone.
listenerMiddleware.startListening({
  actionCreator: languageChosen,
  effect: (action, api) => {
    if ((api.getState() as RootState).auth.token !== null || typeof localStorage === 'undefined') return;
    localStorage.setItem(LANGUAGE_STORAGE_KEY, action.payload);
  },
});
/**
 * Settles once the console's language is on, or has kept the first render waiting long enough: that
 * waits for it rather than flash Korean.
 */
export const firstLanguageShown: Promise<void> = languageTurned(
  store.getState().auth.user?.language ?? signedOutLanguage(),
);
