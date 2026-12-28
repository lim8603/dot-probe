/**
 * Command history of the layout editor (undo and redo, 100 steps).
 *
 * Document, past, future and `renderKey` move together, so one reducer owns them. Keep the
 * transitions pure: React may run an updater twice (StrictMode, concurrent retries), and a command
 * applied inside an updater would then apply twice.
 *
 * The canvas keeps its own features beside the document, so the rebuild timing is decided here:
 * the canvas rebuilds zone, node, port and equipment features only on a render where `renderKey`
 * changed. Right after a drag OL has already updated the features, so the key is not bumped (a
 * rebuild would cut the interaction in progress).
 */
import { useCallback, useMemo, useReducer } from 'react';

import {
  type EditorCommand,
  affectsGeometry,
  applyCommand,
  revertCommand,
  withFollowingCurves,
} from './editorCommands';
import { EMPTY_OVERLAY, type OverlayDocument } from './overlayTypes';

/** Maximum history depth; older commands are dropped. */
const HISTORY_LIMIT = 100;

interface HistoryState {
  doc: OverlayDocument;
  past: EditorCommand[];
  future: EditorCommand[];
  dirty: boolean;
  renderKey: number;
  /** The merge key the last recorded step ran with; a run with the same key joins that step. */
  mergeKey: string | null;
}

type HistoryAction =
  | { type: 'run'; command: EditorCommand; canvasAlreadyUpdated: boolean; mergeKey: string | null }
  | { type: 'undo' }
  | { type: 'redo' }
  | { type: 'reset'; doc: OverlayDocument };

const INITIAL: HistoryState = {
  doc: EMPTY_OVERLAY,
  past: [],
  future: [],
  dirty: false,
  renderKey: 0,
  mergeKey: null,
};

function reduce(state: HistoryState, action: HistoryAction): HistoryState {
  switch (action.type) {
    case 'run': {
      // A node move takes the curved links on it along; the extended command is what is recorded,
      // so undo and redo move both.
      const command = withFollowingCurves(state.doc, action.command);
      // Several presses of one burst (arrow-key nudges) are one step: undo takes the whole burst back.
      const last = state.past.at(-1);
      const joins = action.mergeKey !== null && action.mergeKey === state.mergeKey && last !== undefined;
      const step: EditorCommand = joins
        ? { kind: 'batch', commands: [...(last.kind === 'batch' ? last.commands : [last]), command] }
        : command;
      const past = joins ? [...state.past.slice(0, -1), step] : [...state.past, step];
      return {
        doc: applyCommand(state.doc, command),
        past: past.length > HISTORY_LIMIT ? past.slice(past.length - HISTORY_LIMIT) : past,
        future: [],
        dirty: true,
        renderKey:
          affectsGeometry(command) && !action.canvasAlreadyUpdated
            ? state.renderKey + 1
            : state.renderKey,
        mergeKey: action.mergeKey,
      };
    }
    case 'undo': {
      const command = state.past.at(-1);
      if (!command) return state;
      return {
        doc: revertCommand(state.doc, command),
        past: state.past.slice(0, -1),
        future: [command, ...state.future],
        dirty: true,
        renderKey: state.renderKey + 1,
        mergeKey: null,
      };
    }
    case 'redo': {
      const [command, ...rest] = state.future;
      if (!command) return state;
      return {
        doc: applyCommand(state.doc, command),
        past: [...state.past, command],
        future: rest,
        dirty: true,
        renderKey: state.renderKey + 1,
        mergeKey: null,
      };
    }
    case 'reset':
      return {
        doc: action.doc,
        past: [],
        future: [],
        dirty: false,
        renderKey: state.renderKey + 1,
        mergeKey: null,
      };
  }
}

export interface EditorHistory {
  doc: OverlayDocument;
  renderKey: number;
  canUndo: boolean;
  canRedo: boolean;
  dirty: boolean;
  /**
   * Applies one user action and records it in history.
   *
   * `canvasAlreadyUpdated` = OL has already changed the features itself, so the canvas is correct
   * (`modifyend` of `Modify`); rebuilding then would cut the interaction in progress.
   *
   * `merge` = a key for a burst of small actions: a run whose key equals the last step's joins that
   * step, so one undo takes the burst back. Any run without it, an undo or a redo ends the burst.
   */
  run: (command: EditorCommand, options?: { canvasAlreadyUpdated?: boolean; merge?: string }) => void;
  undo: () => void;
  redo: () => void;
  /** Resets to a version from the server: clears history and the dirty flag. */
  reset: (doc: OverlayDocument) => void;
}

export function useEditorHistory(): EditorHistory {
  const [state, dispatch] = useReducer(reduce, INITIAL);

  const run = useCallback(
    (command: EditorCommand, options?: { canvasAlreadyUpdated?: boolean; merge?: string }) =>
      dispatch({
        type: 'run',
        command,
        canvasAlreadyUpdated: !!options?.canvasAlreadyUpdated,
        mergeKey: options?.merge ?? null,
      }),
    [],
  );
  const undo = useCallback(() => dispatch({ type: 'undo' }), []);
  const redo = useCallback(() => dispatch({ type: 'redo' }), []);
  const reset = useCallback((doc: OverlayDocument) => dispatch({ type: 'reset', doc }), []);

  return useMemo(
    () => ({
      doc: state.doc,
      renderKey: state.renderKey,
      canUndo: state.past.length > 0,
      canRedo: state.future.length > 0,
      dirty: state.dirty,
      run,
      undo,
      redo,
      reset,
    }),
    [state, run, undo, redo, reset],
  );
}
