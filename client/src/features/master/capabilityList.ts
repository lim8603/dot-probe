/**
 * Helpers for capability lists (string chips) in forms.
 *
 * The server's `capabilities` and `capabilities_override` are JSONB values and may hold shapes other
 * than the strings the form edits. The form edits strings only, and saving keeps every non-string
 * entry from the original, so a rename-only save never erases structured capability data.
 */

import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { normalizeChips } from '../../components/chips';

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

/**
 * Merges for saving: the form's edited strings plus the original's non-string entries.
 *
 * When the original is not an array (invalid under the server contract), only the edited list is used.
 */
export function mergeCapabilities(original: unknown, edited: readonly string[]): string[] {
  const preserved = Array.isArray(original)
    ? original.filter((v) => typeof v !== 'string')
    : [];
  return [...normalizeChips(edited), ...preserved] as string[];
}
