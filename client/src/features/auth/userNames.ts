import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';
import { ApiError } from '../../api/types';

type User = components['schemas']['User'];

/**
 * Names read by user id, shared by every screen that says who did something, so a name is asked for
 * once a session. A read that failed for want of the server is dropped, so the next asks again.
 */
const names = new Map<string, Promise<string | null>>();

/**
 * The username of the account `id` names, as a person reads who did something. Reads are open to
 * every signed-in role.
 *
 * `null` = no such account, a malformed id, or an account since deleted: it reads as an unknown user.
 *
 * @throws {@link ApiError} or a network error when the server could not answer; not cached.
 */
export function fetchUserName(id: string): Promise<string | null> {
  const known = names.get(id);
  if (known) return known;
  const read = apiClient.get<User>(`/users/${encodeURIComponent(id)}`).then(
    (user) => (user.state === 'Deleted' ? null : user.username),
    (error: unknown) => {
      if (error instanceof ApiError && (error.status === 404 || error.status === 400)) return null;
      names.delete(id);
      throw error;
    },
  );
  names.set(id, read);
  return read;
}

/** Forgets every name read, as on signing out: the next session asks again under its own rights. */
export function forgetUserNames(): void {
  names.clear();
}

/**
 * The name {@link fetchUserName} reads for `id`: `undefined` while reading, when the read failed,
 * or for no id; `null` = an unknown user.
 */
export function useUserName(id: string | null): string | null | undefined {
  const [read, setRead] = useState<{ id: string; name: string | null } | null>(null);
  useEffect(() => {
    if (id === null) return;
    let live = true;
    fetchUserName(id).then(
      (name) => live && setRead({ id, name }),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [id]);
  return id !== null && read?.id === id ? read.name : undefined;
}
