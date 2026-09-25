import { useCallback, useMemo, useReducer } from 'react';
import { type BackgroundDoc, type DocChange, docChanges } from './backgroundDoc';
import { sameCrs } from './crs';

const HISTORY_LIMIT = 100;

interface State {
  doc: BackgroundDoc;
  past: BackgroundDoc[];
  future: BackgroundDoc[];
}

type Action = { type: 'apply'; doc: BackgroundDoc } | { type: 'undo' } | { type: 'redo' };

function sameDoc(a: BackgroundDoc, b: BackgroundDoc): boolean {
  return a.source === b.source && sameCrs(a.crs, b.crs);
}

function reduce(state: State, action: Action): State {
  switch (action.type) {
    case 'apply':
      if (sameDoc(state.doc, action.doc)) return state;
      return { doc: action.doc, past: [...state.past, state.doc].slice(-HISTORY_LIMIT), future: [] };
    case 'undo': {
      const previous = state.past.at(-1);
      if (!previous) return state;
      return { doc: previous, past: state.past.slice(0, -1), future: [state.doc, ...state.future] };
    }
    case 'redo': {
      const [next, ...rest] = state.future;
      if (!next) return state;
      return { doc: next, past: [...state.past, state.doc], future: rest };
    }
    default:
      return state;
  }
}

export interface BackgroundHistory {
  doc: BackgroundDoc;
  canUndo: boolean;
  canRedo: boolean;
  /** What differs from the baseline version; the save and close confirmations count these. */
  changes: DocChange[];
  /** An edit undone back to the baseline is not unsaved. */
  dirty: boolean;
  apply: (doc: BackgroundDoc) => void;
  undo: () => void;
  redo: () => void;
}

/**
 * Undo history for a background draft, scoped to this session: an unsaved draft is lost on
 * close. It stacks snapshots, not commands. Calibration is five values, and segment and
 * layer arrays are immutable, so untouched elements share references and a snapshot is
 * cheap, with no inverse operation per command. When the baseline version changes, the
 * caller rebuilds it with `key`.
 */
export function useBackgroundHistory(baseline: BackgroundDoc): BackgroundHistory {
  const [state, dispatch] = useReducer(reduce, { doc: baseline, past: [], future: [] });
  const apply = useCallback((doc: BackgroundDoc) => dispatch({ type: 'apply', doc }), []);
  const undo = useCallback(() => dispatch({ type: 'undo' }), []);
  const redo = useCallback(() => dispatch({ type: 'redo' }), []);
  const changes = useMemo(() => docChanges(baseline, state.doc), [baseline, state.doc]);
  return useMemo(
    () => ({
      doc: state.doc,
      canUndo: state.past.length > 0,
      canRedo: state.future.length > 0,
      changes,
      dirty: changes.length > 0,
      apply,
      undo,
      redo,
    }),
    [state, changes, apply, undo, redo],
  );
}
