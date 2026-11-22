import { useEffect, useState } from 'react';
import { apiClient, currentFleetToken } from '../../api/client';
import type { components } from '../../api/generated';
import type { components as fleetComponents } from '../../api/generatedFleet';
import { fleetRequest } from '../fleet/fleetRest';
import { fleetHttpBase } from '../fleet/orderApi';
import { consoleUrlsOf } from '../fleet/useLiveSolutions';

type FleetConsole = components['schemas']['FleetConsole'];
export type AppliedPolicyBody = fleetComponents['schemas']['AppliedPolicyBody'];

/**
 * What the solution's fleet acts on now, for the policy tab beside the stored document.
 *
 * - `idle`: not asked, as the solution is not running and no fleet acts on it.
 * - `other`: the fleet answered, but its policy came from another solution's handover (or none
 *   yet), so its values say nothing about this one.
 * - `failed`: the fleet's address or its answer could not be read; `reason` is the server's text.
 */
export type AppliedPolicy =
  | { state: 'idle' }
  | { state: 'loading' }
  | { state: 'ok'; body: AppliedPolicyBody }
  | { state: 'other' }
  | { state: 'failed'; reason: string };

/**
 * Reads `GET /policy/applied` from the fleet that runs `solutionId`, found through the solution's
 * `fleet-console` answer as monitoring finds it. Read once per solution and run state: the policy a
 * fleet holds changes only with a handover.
 */
export function useAppliedPolicy(solutionId: string, running: boolean): AppliedPolicy {
  const [result, setResult] = useState<{ key: string; value: AppliedPolicy } | null>(null);
  const key = `${solutionId}:${running}`;

  useEffect(() => {
    if (!running) return;
    const controller = new AbortController();
    const { signal } = controller;
    const settle = (value: AppliedPolicy) => {
      if (!signal.aborted) setResult({ key, value });
    };
    (async () => {
      const answer = await apiClient
        .get<FleetConsole>(`/solutions/${encodeURIComponent(solutionId)}/fleet-console`, { signal })
        .catch(() => null);
      const urls = consoleUrlsOf(answer);
      const token = currentFleetToken();
      if (urls === null || urls.length === 0 || !token) {
        settle({ state: 'failed', reason: urls === null ? 'fleet-console' : 'token' });
        return;
      }
      const response = await fleetRequest('/policy/applied', token, { signal }, fleetHttpBase(urls[0]));
      const body = (await response.json()) as AppliedPolicyBody;
      const ours = typeof body.solution === 'string' && body.solution.toLowerCase() === solutionId.toLowerCase();
      settle(ours ? { state: 'ok', body } : { state: 'other' });
    })().catch((error: unknown) => {
      settle({ state: 'failed', reason: error instanceof Error ? error.message : String(error) });
    });
    return () => controller.abort();
  }, [key, solutionId, running]);

  if (!running) return { state: 'idle' };
  return result?.key === key ? result.value : { state: 'loading' };
}
