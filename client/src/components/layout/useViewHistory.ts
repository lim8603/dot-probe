import { useState } from 'react';
import { useLocation, useNavigate, useNavigationType } from 'react-router-dom';

export interface ViewHistory {
  canGoBack: boolean;
  canGoForward: boolean;
  goBack: () => void;
  goForward: () => void;
}

/**
 * 앱 내부 뒤로/앞으로 (시안 `viewHistory`/`historyIndex`).
 *
 * 브라우저 History API 는 "뒤로 갈 수 있나"를 묻는 방법을 주지 않는다. 대신
 * react-router 가 세션 히스토리 엔트리마다 `state.idx`(0부터 증가하는 위치)를
 * 심어 두므로, 그 값과 **지금까지 본 최대 idx** 두 개면 양쪽 가능 여부가 나온다.
 *
 * - `canGoBack`  = idx > 0
 * - `canGoForward` = idx < maxIdx
 *
 * `PUSH` 는 앞쪽 엔트리를 잘라내므로 그 순간 maxIdx 를 현재 위치로 되돌린다 —
 * 안 그러면 이미 사라진 앞 기록을 가리키는 화살표가 계속 켜져 있게 된다.
 *
 * 자체 히스토리 스택을 따로 들지 않는 이유: 스택을 들면 브라우저 버튼이나 뒤로
 * 제스처로 이동했을 때 두 기록이 갈라지고, 그때부터 화살표가 실제 히스토리와
 * 다른 곳을 가리킨다.
 *
 * maxIdx 는 effect 가 아니라 **렌더 중 키 전환**으로 맞춘다(`useMapBackground`
 * 와 같은 규율) — effect 에서 setState 하면 이동마다 렌더가 한 번 더 돈다.
 */
export function useViewHistory(): ViewHistory {
  const navigate = useNavigate();
  const location = useLocation();
  const navigationType = useNavigationType();
  // 라우팅이 일어나면 이 훅을 쓰는 컴포넌트가 어차피 다시 그려지므로, 현재
  // 위치는 저장하지 않고 그때그때 읽는다.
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
