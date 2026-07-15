import { useCallback, useEffect, useRef } from 'react';

/**
 * 디바운스 콜백 훅 (TASK-058C — 058B 리뷰 백로그: 뷰마다 복붙되던
 * `filterDebounce` ref + 정리 effect 패턴 추출).
 *
 * - 반환 함수는 아이덴티티가 안정적이라 그대로 이벤트 핸들러에 넘겨도 된다.
 * - 최신 `callback` 을 ref 로 추적하므로 호출 시점에 stale 클로저가 없다.
 * - 언마운트 시 대기 중인 타이머를 정리한다.
 */
export function useDebouncedCallback<Args extends unknown[]>(
  callback: (...args: Args) => void,
  delayMs = 300,
): (...args: Args) => void {
  const callbackRef = useRef(callback);
  useEffect(() => {
    callbackRef.current = callback;
  });

  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);

  return useCallback(
    (...args: Args) => {
      clearTimeout(timer.current);
      timer.current = setTimeout(() => callbackRef.current(...args), delayMs);
    },
    [delayMs],
  );
}
