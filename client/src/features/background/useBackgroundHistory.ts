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
  /** 출발 버전과 무엇이 다른가 — 저장 확인 · 닫기 확인이 그대로 센다. */
  changes: DocChange[];
  /** 고쳤다 되돌려서 같아지면 미저장이 아니다. */
  dirty: boolean;
  apply: (doc: BackgroundDoc) => void;
  undo: () => void;
  redo: () => void;
}

/**
 * 배경 초안의 되돌리기 이력 — 범위는 「이 세션」이다(디자인 #187 확인: 저장 전 초안은 닫으면
 * 사라진다). 명령이 아니라 **스냅샷**을 쌓는다: 보정은 값 다섯, 선분 · 레이어 배열은 불변으로 다뤄
 * 고치지 않은 원소는 참조를 공유하므로 스냅샷이 싸고, 역연산을 명령마다 지을 일이 없다. 출발 버전이
 * 바뀌면 부르는 쪽이 `key` 로 다시 세운다.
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
