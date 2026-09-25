import { useState } from 'react';
import { useLocation, useNavigate, useNavigationType } from 'react-router-dom';

export interface ViewHistory {
  canGoBack: boolean;
  canGoForward: boolean;
  goBack: () => void;
  goForward: () => void;
}

/**
 * In-app back and forward.
 *
 * The browser History API offers no way to ask "can I go back". react-router stores `state.idx` (a
 * position counting up from 0) in every session history entry, so that value plus **the largest
 * idx seen so far** answers both directions.
 *
 * - `canGoBack` = idx > 0
 * - `canGoForward` = idx < maxIdx
 *
 * `PUSH` truncates the forward entries, so maxIdx resets to the current position at that moment;
 * otherwise the forward arrow stays lit for history that no longer exists.
 *
 * No separate history stack: with one, navigating through the browser buttons or a back gesture
 * would split the two records and the arrows would point somewhere else than the real history.
 *
 * maxIdx is adjusted by a **key change during render**, not an effect; a setState in an effect
 * would cost an extra render per navigation.
 */
export function useViewHistory(): ViewHistory {
  const navigate = useNavigate();
  const location = useLocation();
  const navigationType = useNavigationType();
  // Routing re-renders any component using this hook anyway, so the current position is read on
  // the spot rather than stored.
  const idx = (window.history.state as { idx?: number } | null)?.idx ?? 0;
  const [maxIdx, setMaxIdx] = useState(idx);
  const [prevKey, setPrevKey] = useState(location.key);

  if (location.key !== prevKey) {
    setPrevKey(location.key);
    setMaxIdx(navigationType === 'PUSH' ? idx : Math.max(maxIdx, idx));
  }

  return {
    canGoBack: idx > 0,
    canGoForward: idx < maxIdx,
    goBack: () => navigate(-1),
    goForward: () => navigate(1),
  };
}
