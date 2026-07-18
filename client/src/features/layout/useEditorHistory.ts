/**
 * 명령 이력 (ui_spec §4: Command Pattern, 100단계).
 *
 * 문서·past·future·renderKey 는 서로 맞물려 움직이므로 **한 리듀서**로 묶는다.
 * 초기 구현은 `setFuture` 업데이터 안에서 `setDoc` 을 호출했는데, React 가
 * 업데이터를 두 번 실행하면(StrictMode·concurrent 재시도) 명령이 두 번 적용돼
 * redo 한 번에 존이 두 개 생겼다 — 업데이터는 순수해야 한다.
 *
 * 캔버스 피처와 문서가 두 벌이라 재생성 시점도 여기서 정한다: `renderKey` 가
 * 바뀐 렌더에서만 캔버스가 존 피처를 다시 만든다. 정점 드래그 직후에는 OL 이
 * 이미 피처를 고쳐놨으므로 올리지 않는다(진행 중 상호작용이 끊긴다).
 */
import { useCallback, useMemo, useReducer } from 'react';

import {
  type EditorCommand,
  affectsGeometry,
  applyCommand,
  revertCommand,
} from './editorCommands';
import { EMPTY_OVERLAY, type OverlayDocument } from './overlayTypes';

/** ui_spec §4 — 이력 상한. */
const HISTORY_LIMIT = 100;

interface HistoryState {
  doc: OverlayDocument;
  past: EditorCommand[];
  future: EditorCommand[];
  dirty: boolean;
  renderKey: number;
}

type HistoryAction =
  | { type: 'run'; command: EditorCommand; canvasAlreadyUpdated: boolean }
  | { type: 'undo' }
  | { type: 'redo' }
  | { type: 'reset'; doc: OverlayDocument };

const INITIAL: HistoryState = {
  doc: EMPTY_OVERLAY,
  past: [],
  future: [],
  dirty: false,
  renderKey: 0,
};

function reduce(state: HistoryState, action: HistoryAction): HistoryState {
  switch (action.type) {
    case 'run': {
      const past = [...state.past, action.command];
      return {
        doc: applyCommand(state.doc, action.command),
        past: past.length > HISTORY_LIMIT ? past.slice(past.length - HISTORY_LIMIT) : past,
        future: [],
        dirty: true,
        renderKey:
          affectsGeometry(action.command) && !action.canvasAlreadyUpdated
            ? state.renderKey + 1
            : state.renderKey,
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
      };
    }
    case 'reset':
      return {
        doc: action.doc,
        past: [],
        future: [],
        dirty: false,
        renderKey: state.renderKey + 1,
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
   * 사용자 동작 1건을 이력에 남기며 적용.
   *
   * `canvasAlreadyUpdated` = OL 이 피처를 직접 바꿔 캔버스가 이미 맞는 경우
   * (Modify 의 `modifyend`). 이때 재생성하면 진행 중인 상호작용이 끊긴다.
   */
  run: (command: EditorCommand, options?: { canvasAlreadyUpdated?: boolean }) => void;
  undo: () => void;
  redo: () => void;
  /** 서버에서 온 판으로 리셋 — 이력을 비우고 dirty 를 내린다. */
  reset: (doc: OverlayDocument) => void;
}

export function useEditorHistory(): EditorHistory {
  const [state, dispatch] = useReducer(reduce, INITIAL);

  const run = useCallback(
    (command: EditorCommand, options?: { canvasAlreadyUpdated?: boolean }) =>
      dispatch({ type: 'run', command, canvasAlreadyUpdated: !!options?.canvasAlreadyUpdated }),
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
