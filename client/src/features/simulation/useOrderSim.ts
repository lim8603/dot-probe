import { useCallback, useEffect, useRef, useState } from 'react';
import { useAppSelector } from '../../app/hooks';
import { ORDER_SIM_URL, cancelSimOrder, controlSim, fetchSimState } from './orderSimApi';
import type { SimControl } from './orderSimApi';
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

export interface RunControlState {
  /** 응답을 기다리는 중 — 버튼을 잠근다. */
  busy: boolean;
  /** 마지막 시도가 실패했다(권한 등). */
  failed: boolean;
  send: (action: SimControl) => void;
}

/**
 * 실행 바 제어(시작/정지/리셋).
 *
 * 취소와 같은 규율 — **낙관적으로 상태를 바꾸지 않는다.** 지금 도는지는 `/state`
 * 가 답하고 다음 폴링(1초)에 들어온다. 여기서 미리 `running` 을 뒤집으면, 서버가
 * 실제로 못 받은 경우 화면만 정지했다고 말한다.
 *
 * 대신 **응답을 기다리는 동안 버튼을 잠근다** — 눌렀는지 아닌지 모르는 1초가
 * 이 버튼에서 가장 나쁜 구간이다.
 */
export function useRunControl(): RunControlState {
  const token = useAppSelector((s) => s.auth.token);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);

  const send = useCallback(
    (action: SimControl) => {
      if (!token) return;
      setBusy(true);
      setFailed(false);
      void controlSim(ORDER_SIM_URL, token, action)
        .catch(() => setFailed(true))
        .finally(() => setBusy(false));
    },
    [token],
  );

  return { busy, failed, send };
}

/**
 * 취소 실패 사유 — 상태 코드별로 다른 말을 해야 하는 것만 갈라 둔다.
 *
 * `refused`(409)는 **오늘의 플릿에서는 나오지 않는다** — `CancelOrder` 는 판정
 * 없이 큐에 넣고 언제나 수용으로 답한다(ADR-034). 계약에는 있는 값이라 사상은
 * 남기지만, 이 상태를 실제로 보는 화면 설계를 여기 얹지 않는다.
 */
export type WithdrawError = 'forbidden' | 'refused' | 'unreachable';

export interface WithdrawState {
  /** 응답을 기다리는 중인 `external_id` 들. */
  pending: Record<string, true>;
  /** 마지막 실패 — 성공하거나 다시 누르면 지워진다. */
  failed: Record<string, WithdrawError>;
  withdraw: (externalId: string) => void;
}

/**
 * 지목형 취소 호출부.
 *
 * **성공해도 화면을 직접 고치지 않는다** — 취소의 결과는 플릿이 상태 스트림으로
 * 보내고 그것이 다음 폴링에 그 행으로 들어온다. 여기서 낙관적으로 `cancelled` 를
 * 칠하면, 플릿이 실제로는 취소하지 못한 경우(이미 완료) 화면만 취소라고 말하는
 * **두 번째 진실**이 생긴다.
 *
 * 실패는 반대로 **반드시 화면에 남긴다**. 눌렀는데 아무 일도 일어나지 않는 것이
 * 이 버튼에서 가장 나쁜 결과다(#125·#130 이 연달아 닫은 침묵).
 */
/** 키 하나를 뺀 사본. 없으면 원본을 그대로 돌려 불필요한 리렌더를 만들지 않는다. */
function forget<T>(map: Record<string, T>, key: string): Record<string, T> {
  if (!(key in map)) return map;
  const next = { ...map };
  delete next[key];
  return next;
}

export function useWithdraw(): WithdrawState {
  const token = useAppSelector((s) => s.auth.token);
  const [pending, setPending] = useState<Record<string, true>>({});
  const [failed, setFailed] = useState<Record<string, WithdrawError>>({});

  const withdraw = useCallback(
    (externalId: string) => {
      if (!token) return;
      setPending((p) => ({ ...p, [externalId]: true }));
      setFailed((f) => forget(f, externalId));
      void cancelSimOrder(ORDER_SIM_URL, token, externalId)
        .catch((e: unknown) => {
          const status = e instanceof Error ? e.message : '';
          const reason: WithdrawError =
            status === 'orderSim:403'
              ? 'forbidden'
              : status === 'orderSim:409'
                ? 'refused'
                : 'unreachable';
          setFailed((f) => ({ ...f, [externalId]: reason }));
        })
        .finally(() => {
          setPending((p) => forget(p, externalId));
        });
    },
    [token],
  );

  return { pending, failed, withdraw };
}
