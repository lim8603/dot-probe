import { useSyncExternalStore } from 'react';

/** A value written at event rate outside React state, read by the few components that show it. */
export interface LiveValue<T> {
  get: () => T;
  set: (value: T) => void;
  subscribe: (listener: () => void) => () => void;
}

/**
 * Creates a live value.
 *
 * Pointer coordinates change on every `pointermove` (60 – 120 Hz). Held as state in an editor view,
 * each move would re-render the whole view to update one status bar text; held here, only the
 * readout subscribed through {@link useLiveValue} re-renders. `set` is a stable detached function, so
 * it can go straight to an event prop.
 */
export function createLiveValue<T>(initial: T): LiveValue<T> {
  let current = initial;
  const listeners = new Set<() => void>();
  return {
    get: () => current,
    set: (value) => {
      current = value;
      listeners.forEach((listener) => listener());
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

/** The current value of `live`; the calling component re-renders when it changes. */
export function useLiveValue<T>(live: LiveValue<T>): T {
  return useSyncExternalStore(live.subscribe, live.get);
}
