import { useCallback, useEffect, useRef, useState } from 'react';
import { useAppSelector } from '../../app/hooks';
import { OrderSimRequestError, cancelSimOrder, controlSim, fetchSimState } from './orderSimApi';
import type { SimControl } from './orderSimApi';
import type { SimSnapshot } from './orderSimTypes';

/** Poll interval. The schedule countdown is in seconds, so there is no reason to poll faster. */
const POLL_MS = 1000;

export interface OrderSimState {
  snapshot: SimSnapshot | null;
  /** Reason key when the last read failed. */
  error: 'unreachable' | 'unauthorized' | null;
  /** No response received yet. */
  loading: boolean;
}

/** What one simulator answered, kept with its address so another simulator's never shows. */
interface HeldSim {
  url: string | null;
  snapshot: SimSnapshot | null;
  error: OrderSimState['error'];
  answered: boolean;
}

/**
 * Polls order-sim `/state` at `url`; null polls nothing (the address is not known yet).
 *
 * The last snapshot is never cleared while the address stays: blanking the screen on
 * disconnect would read as "the simulator did nothing". The error is carried alongside
 * instead, so the connection chip says the numbers on screen are old. A dead simulator with
 * its last numbers still on screen is the most dangerous lie this screen can tell. A new
 * address is another simulator, so the render that names it already shows nothing of the
 * previous one.
 */
export function useOrderSim(url: string | null): OrderSimState {
  const token = useAppSelector((s) => s.auth.fleetToken);
  const [held, setHeld] = useState<HeldSim>({ url, snapshot: null, error: null, answered: false });
  const own = held.url === url;
  const snapshot = own ? held.snapshot : null;
  const error = own ? held.error : null;
  const loading = !own || !held.answered;
  const alive = useRef(true);

  const poll = useCallback(async () => {
    if (!token || url === null) return;
    try {
      const next = await fetchSimState(url, token);
      if (!alive.current) return;
      setHeld({ url, snapshot: next, error: null, answered: true });
    } catch (e) {
      if (!alive.current) return;
      const reason = e instanceof OrderSimRequestError && e.status === 401 ? 'unauthorized' : 'unreachable';
      setHeld((prev) => ({
        url,
        snapshot: prev.url === url ? prev.snapshot : null,
        error: reason,
        answered: true,
      }));
    }
  }, [token, url]);

  useEffect(() => {
    alive.current = true;
    // Schedule the next poll after the previous one finishes, not on an interval: when the
    // server slows down an interval piles up requests, and the pile slows the server further.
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
  /** Waiting for a response; locks the buttons. */
  busy: boolean;
  /** The last attempt failed (e.g. permission). */
  failed: boolean;
  /** Why, in the operator's language, when the simulator gave the failure a code. */
  reason: string | null;
  send: (action: SimControl) => void;
}

/**
 * Run bar control (start, stop, reset).
 *
 * Same discipline as cancel: no optimistic state change. Whether it runs comes from
 * `/state` on the next poll (1 s). Flipping `running` here first would make the screen
 * claim a stop the server may never have taken.
 *
 * Instead the buttons lock while the response is pending: a second of not knowing
 * whether the press registered is the worst stretch for this button.
 */
export function useRunControl(url: string): RunControlState {
  const token = useAppSelector((s) => s.auth.fleetToken);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const [reason, setReason] = useState<string | null>(null);

  const send = useCallback(
    (action: SimControl) => {
      if (!token) return;
      setBusy(true);
      setFailed(false);
      setReason(null);
      void controlSim(url, token, action)
        .catch((e: unknown) => {
          setFailed(true);
          setReason(e instanceof OrderSimRequestError && e.problem?.reason_code ? e.message : null);
        })
        .finally(() => setBusy(false));
    },
    [token, url],
  );

  return { busy, failed, reason, send };
}

/**
 * Cancel failure reasons, split only where the status code calls for different wording.
 *
 * `refused` (409) does not happen against today's fleet: `CancelOrder` queues without
 * judging and always answers accepted (ADR-034). It is a contract value so the mapping
 * stays, but no screen design is built around seeing it.
 */
export type WithdrawError = 'forbidden' | 'refused' | 'unreachable';

/** A cancel that did not go through: which way, and the fleet's own reason where it gave one. */
export interface WithdrawFailure {
  kind: WithdrawError;
  words?: string;
}

/**
 * Tells how a cancel failed. The simulator answers one status for a fleet it could not reach and for
 * one that answered it cannot, so the code tells the two apart: the second reached the fleet, and
 * its reason is what the person has to act on.
 */
export function withdrawFailure(error: unknown): WithdrawFailure {
  if (!(error instanceof OrderSimRequestError)) return { kind: 'unreachable' };
  if (error.problem?.reason_code === 'order_sim.withdrawal_refused') {
    return { kind: 'refused', words: error.message };
  }
  if (error.status === 403) return { kind: 'forbidden' };
  return { kind: error.status === 409 ? 'refused' : 'unreachable' };
}

export interface WithdrawState {
  /** `external_id`s waiting for a response. */
  pending: Record<string, true>;
  /** Last failure; cleared on success or on the next press. */
  failed: Record<string, WithdrawFailure>;
  withdraw: (externalId: string) => void;
}

/**
 * Targeted cancel caller.
 *
 * Success does not edit the screen: the fleet sends the cancel outcome on the status
 * stream, and it reaches the row on the next poll. Painting `cancelled` optimistically
 * would create a second truth whenever the fleet could not cancel (already completed).
 *
 * Failure, on the other hand, always stays on screen: pressing and seeing nothing happen is
 * the worst result for this button.
 */
/** Copy without one key. Returns the original when the key is absent, avoiding a needless re-render. */
function forget<T>(map: Record<string, T>, key: string): Record<string, T> {
  if (!(key in map)) return map;
  const next = { ...map };
  delete next[key];
  return next;
}

export function useWithdraw(url: string): WithdrawState {
  const token = useAppSelector((s) => s.auth.fleetToken);
  const [pending, setPending] = useState<Record<string, true>>({});
  const [failed, setFailed] = useState<Record<string, WithdrawFailure>>({});

  const withdraw = useCallback(
    (externalId: string) => {
      if (!token) return;
      setPending((p) => ({ ...p, [externalId]: true }));
      setFailed((f) => forget(f, externalId));
      void cancelSimOrder(url, token, externalId)
        .catch((e: unknown) => {
          setFailed((f) => ({ ...f, [externalId]: withdrawFailure(e) }));
        })
        .finally(() => {
          setPending((p) => forget(p, externalId));
        });
    },
    [token, url],
  );

  return { pending, failed, withdraw };
}
