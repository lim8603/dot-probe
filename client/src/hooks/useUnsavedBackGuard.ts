import { useCallback, useEffect, useLayoutEffect, useRef } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';

const GUARD_KEY = 'unsavedBackGuard';

function hasGuard(state: unknown): boolean {
  return typeof state === 'object' && state !== null && (state as Record<string, unknown>)[GUARD_KEY] === true;
}

/**
 * The app state of the browser's current history entry. React Router keeps it under `usr`. Read
 * from the browser rather than from `useLocation`, because the router commits location changes in
 * a transition: a push followed quickly by Back can leave React's location unchanged throughout.
 */
function entryState(): unknown {
  return (window.history.state as { usr?: unknown } | null)?.usr;
}

export interface UnsavedBackGuard {
  /** The user chose to stay: the guard entry goes back on, so the next Back asks again. */
  stay: () => void;
  /** The user chose to discard: leaves to where Back was going. */
  leave: () => void;
  /**
   * Navigation options for the page's own exits (close, save, a link). The guard is released, and
   * when it is the current entry the exit replaces it, so Back from where the page went lands on
   * the page once rather than twice.
   */
  exitOptions: () => { replace: boolean };
}

/**
 * Makes the browser's Back (or a mouse back button) ask before leaving a page with unsaved changes.
 *
 * The app's router is not a data router, so `useBlocker` is unavailable, and a history pop cannot
 * be cancelled once it happens. Instead, while `dirty`, one extra history entry with the same URL
 * (the guard) is pushed on top. Back then pops only the guard: the URL and the page stay, and
 * `onBack` runs so the page can show its leave dialog. The dialog answers with `stay` (push the
 * guard again) or `leave` (go back one more entry, past the page). When the page becomes clean
 * the guard is popped again, so a saved page never needs two Backs to leave.
 *
 * Only Back is guarded. A jump of several entries from the browser's history menu still leaves,
 * and the page's own links and close button keep their own confirmation.
 */
export function useUnsavedBackGuard(dirty: boolean, onBack: () => void): UnsavedBackGuard {
  const location = useLocation();
  const navigate = useNavigate();
  // Whether this page pushed a guard entry that has not been popped yet.
  const armedRef = useRef(false);
  const locationRef = useRef(location);
  const onBackRef = useRef(onBack);
  // Declared first, so the effects below read this render's values.
  useLayoutEffect(() => {
    locationRef.current = location;
    onBackRef.current = onBack;
  });

  const pushGuard = useCallback(() => {
    const current = locationRef.current;
    const state = typeof current.state === 'object' && current.state !== null ? current.state : {};
    armedRef.current = true;
    void navigate(`${current.pathname}${current.search}${current.hash}`, {
      state: { ...state, [GUARD_KEY]: true },
    });
  }, [navigate]);

  // Arm on the first change; disarm (popping the guard if it is the current entry) once clean. A
  // page reloaded on its guard entry adopts that entry instead of stacking a second one. A layout
  // effect, so Back is guarded from the frame the change is shown in: a change made outside a React
  // event (a map click) would otherwise leave the push pending past paint.
  useLayoutEffect(() => {
    if (dirty && !armedRef.current) {
      if (hasGuard(entryState())) armedRef.current = true;
      else pushGuard();
    } else if (!dirty && armedRef.current) {
      armedRef.current = false;
      if (hasGuard(entryState())) void navigate(-1);
    }
  }, [dirty, pushGuard, navigate]);

  // The guard was popped while armed: that was Back. The page's own pops (`leave`, disarming)
  // clear `armedRef` before they go, so they are not taken for Back.
  useEffect(() => {
    const onPop = () => {
      if (!armedRef.current || hasGuard(entryState())) return;
      armedRef.current = false;
      onBackRef.current();
    };
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }, []);

  const stay = useCallback(() => {
    if (!armedRef.current) pushGuard();
  }, [pushGuard]);

  const leave = useCallback(() => {
    armedRef.current = false;
    void navigate(-1);
  }, [navigate]);

  const exitOptions = useCallback(() => {
    armedRef.current = false;
    return { replace: hasGuard(entryState()) };
  }, []);

  return { stay, leave, exitOptions };
}
