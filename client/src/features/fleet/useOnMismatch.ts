import { useEffect, useState } from 'react';

import { currentFleetToken } from '../../api/client';
import type { components as solution } from '../../api/generated';
import type { components } from '../../api/generatedFleet';
import { fetchAllPages } from '../../api/pages';
import { fleetRequest } from './fleetRest';

type Payload = solution['schemas']['Payload'];

/** What the fleet does with a payload that is not the order's: waits for a place, puts it away, or carries it on. */
export type OnMismatch = components['schemas']['OnMismatch'];

const ANSWERS: readonly OnMismatch[] = ['wait', 'put_away', 'carry_on'];

/** Reads it out of `GET /policy/applied`; null where the fleet has no policy yet or the word is new. */
export function onMismatchOf(body: components['schemas']['AppliedPolicyBody']): OnMismatch | null {
  if (!body.solution) return null;
  const policy = body.policy as { payload_hold?: { on_mismatch?: unknown } } | null | undefined;
  const value = policy?.payload_hold?.on_mismatch;
  return ANSWERS.find((answer) => answer === value) ?? null;
}

/**
 * What payload type `name` says itself, which stands above the policy; null where it leaves it to the
 * policy, as an order that names no type and a type no longer declared do.
 */
export function onMismatchOfType(payloads: readonly Pick<Payload, 'name' | 'on_mismatch'>[], name: string): OnMismatch | null {
  return payloads.find((payload) => payload.name === name)?.on_mismatch ?? null;
}

/**
 * What the fleet the console commands does with such a payload of type `payloadType`; null until it is
 * known, or where it cannot be. The type is empty for an order that names none, and null where the
 * order is not known.
 */
export function useOnMismatch(payloadType: string | null): OnMismatch | null {
  const [value, setValue] = useState<OnMismatch | null>(null);
  useEffect(() => {
    const token = currentFleetToken();
    if (!token || payloadType === null) return;
    const controller = new AbortController();
    const ofPolicy = fleetRequest('/policy/applied', token, { signal: controller.signal })
      .then((response) => response.json())
      .then((body) => onMismatchOf(body as components['schemas']['AppliedPolicyBody']));
    const ofType = payloadType ? fetchAllPages<Payload>('/payloads', undefined, controller.signal) : Promise.resolve([]);
    Promise.all([ofPolicy, ofType])
      .then(([policy, payloads]) => {
        if (!controller.signal.aborted) setValue(policy && (onMismatchOfType(payloads, payloadType) ?? policy));
      })
      // Unknown is an answer of its own here: the dialog then says what holds either way.
      .catch(() => undefined);
    return () => controller.abort();
  }, [payloadType]);
  return value;
}
