import { useEffect, useState } from 'react';

import { currentFleetToken } from '../../api/client';
import type { components } from '../../api/generatedFleet';
import { fleetRequest } from './fleetRest';

/** What the fleet does with a payload that is not the order's: waits for a place, or carries it on. */
export type OnMismatch = 'wait' | 'carry_on';

/** Reads it out of `GET /policy/applied`; null where the fleet has no policy yet or the word is new. */
export function onMismatchOf(body: components['schemas']['AppliedPolicyBody']): OnMismatch | null {
  if (!body.solution) return null;
  const policy = body.policy as { payload_hold?: { on_mismatch?: unknown } } | null | undefined;
  const value = policy?.payload_hold?.on_mismatch;
  return value === 'wait' || value === 'carry_on' ? value : null;
}

/** What the fleet the console commands does with such a payload; null until it is known, or where it cannot be. */
export function useOnMismatch(): OnMismatch | null {
  const [value, setValue] = useState<OnMismatch | null>(null);
  useEffect(() => {
    const token = currentFleetToken();
    if (!token) return;
    const controller = new AbortController();
    fleetRequest('/policy/applied', token, { signal: controller.signal })
      .then((response) => response.json())
      .then((body) => setValue(onMismatchOf(body as components['schemas']['AppliedPolicyBody'])))
      // Unknown is an answer of its own here: the dialog then says what holds either way.
      .catch(() => undefined);
    return () => controller.abort();
  }, []);
  return value;
}
