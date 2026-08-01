import { useCallback, useEffect, useRef, useState } from 'react';
import { useAppSelector } from '../../app/hooks';
import { ORDER_SIM_URL, fetchSimState } from './orderSimApi';
import type { SimSnapshot } from './orderSimTypes';

/** 폴링 주기. 예약 카운트다운이 초 단위라 그보다 촘촘할 이유가 없다. */
const POLL_MS = 1000;

export interface OrderSimState {
  snapshot: SimSnapshot | null;
  /** 마지막 읽기가 실패했을 때의 사유 키 — `unreachable` / `unauthorized`. */
  error: 'unreachable' | 'unauthorized' | null;
  /** 첫 응답을 아직 못 받았다. */
  loading: boolean;
}

/**
 * order-sim `/state` 폴링.
 *
 * **마지막 스냅샷을 지우지 않는다** — 연결이 끊겼을 때 화면을 비우면 "시뮬레이터가
 * 아무것도 안 했다"로 읽힌다. 대신 오류를 함께 실어, 연결 칩이 지금 보는 숫자가
 * 과거의 것임을 말하게 한다(시안 §2.5 — 시뮬레이터가 죽었는데 마지막 숫자가
 * 그대로 떠 있는 것이 이 화면에서 가장 위험한 거짓말이다).
 */
export function useOrderSim(): OrderSimState {
  const token = useAppSelector((s) => s.auth.token);
  const [snapshot, setSnapshot] = useState<SimSnapshot | null>(null);
  const [error, setError] = useState<OrderSimState['error']>(null);
  const [loading, setLoading] = useState(true);
  const alive = useRef(true);

  const poll = useCallback(async () => {
    if (!token) return;
    try {
      const next = await fetchSimState(ORDER_SIM_URL, token);
      if (!alive.current) return;
      setSnapshot(next);
      setError(null);
    } catch (e) {
      if (!alive.current) return;
      setError(e instanceof Error && e.message === 'orderSim:401' ? 'unauthorized' : 'unreachable');
    } finally {
      if (alive.current) setLoading(false);
    }
  }, [token]);

  useEffect(() => {
    alive.current = true;
    // 인터벌이 아니라 **한 번 끝난 뒤 다음을 건다** — 서버가 느려지면 인터벌은
    // 요청을 쌓아 올리고, 그 더미가 다시 서버를 느리게 만든다.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const loop = async () => {
      await poll();
      if (alive.current) timer = setTimeout(() => void loop(), POLL_MS);
    };
    void loop();
    return () => {
      alive.current = false;
      if (timer !== undefined) clearTimeout(timer);
    };
  }, [poll]);

  return { snapshot, error, loading };
}
