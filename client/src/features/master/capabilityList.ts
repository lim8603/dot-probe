/**
 * Helpers for capability lists (string chips) in forms.
 *
 * The server's `capabilities` and `capabilities_override` are lists of capability names: the
 * Solution refuses any other entry, so the form edits and saves the whole list as strings.
 */

import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';

type CapabilityEntry = { id: string; robot: boolean; equipment: boolean };

/**
 * Loads the capability catalogue from the server as the form's suggestions (ADR-038).
 *
 * Copying the list into the client would keep the vocabulary in two places, the drift the catalogue
 * exists to remove. On failure the list is empty: input stays free-form and the server rejects
 * unknown values anyway.
 */
export function useCapabilityOptions(subject: 'robot' | 'equipment'): string[] {
  const [options, setOptions] = useState<string[]>([]);
  useEffect(() => {
    let alive = true;
    void apiClient
      .get<CapabilityEntry[]>('/capabilities')
      .then((entries) => {
        if (alive) setOptions(entries.filter((e) => e[subject]).map((e) => e.id));
      })
      .catch(() => {
        if (alive) setOptions([]);
      });
    return () => {
      alive = false;
    };
  }, [subject]);
  return options;
}

/** Returns only the string entries, the ones the form can show and edit. */
export function asStringArray(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string') : [];
}
