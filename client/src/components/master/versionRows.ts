/**
 * One row of the version tab, normalised so backgrounds, protocols, work instructions and
 * job templates share a table: version, published at, published by, origin, references.
 *
 * The three server rows (`ProtocolVersion`, `WorkInstructionVersion`, `JobTemplateVersion`)
 * share these fields and go through {@link toVersionRow}. Background versions name them
 * differently and derive the origin from the import job, so callers build a
 * {@link VersionRow} themselves. See ADR-065.
 */

export type VersionOrigin =
  /** Republished from an older version. */
  | { kind: 'restored'; from: number }
  /** First version imported from a file; only backgrounds know the format. */
  | { kind: 'import'; format?: string }
  /** Published by the background editor. */
  | { kind: 'editor' }
  /** First version of a blank background. */
  | { kind: 'blank' }
  /** Edited and saved on the card; the default for protocols, work instructions and job templates. */
  | { kind: 'save' };

export interface VersionRow {
  /** Table key; the version number is unique within a domain. */
  version: number;
  publishedAt: string;
  publishedBy: string | null;
  origin: VersionOrigin;
  /** Non-draft solutions pinning this version; `null` = not counted yet (backgrounds count separately). */
  references: number | null;
}

/** Origin label shared by the version tab and the re-pin dialog; `t` is the `common` namespace. */
export function originLabel(origin: VersionOrigin, t: (key: string, options?: Record<string, unknown>) => string): string {
  switch (origin.kind) {
    case 'restored':
      return t('versions.origin.restored', { from: origin.from });
    case 'import':
      return origin.format ? t('versions.origin.importFormat', { format: origin.format }) : t('versions.origin.import');
    case 'editor':
      return t('versions.origin.editor');
    case 'blank':
      return t('versions.origin.blank');
    default:
      return t('versions.origin.save');
  }
}

/** Fields shared by protocol, work instruction and job template version rows. */
export interface ServerVersionLike {
  version: number;
  created_at: string;
  created_by_name?: string | null;
  restored_from?: number | null;
  referenced_by: number;
}

/**
 * Maps a server version row to a table row. Origin comes from structure only: restored when
 * `restored_from` is set, otherwise saved. The server does not record whether v1 was
 * imported, so this does not guess.
 */
export function toVersionRow(row: ServerVersionLike): VersionRow {
  return {
    version: row.version,
    publishedAt: row.created_at,
    publishedBy: row.created_by_name ?? null,
    origin: row.restored_from != null ? { kind: 'restored', from: row.restored_from } : { kind: 'save' },
    references: row.referenced_by,
  };
}

/** Newest first; the table sorts itself rather than trusting server order (current = first row). */
export function sortNewestFirst<T extends { version: number }>(rows: T[]): T[] {
  return [...rows].sort((a, b) => b.version - a.version);
}

/** Fields shared by `ProtocolReference`, `WorkInstructionReference` and `JobTemplateReference`. */
export interface ReferenceLike {
  /** `draft` | `live` | `retired`. */
  lifecycle: string;
  /** Pinned version; `null` for drafts, which pin the head on promotion. */
  version?: number | null;
}

/**
 * Pin note for the save bar: how many non-draft solutions pin the head. When non-zero,
 * saving creates v{head+1} (a server rule the UI only announces); `null` means an in-place save.
 */
export function pinNoteFor(references: ReferenceLike[], head: number): { count: number; next: number } | null {
  const count = references.filter((r) => r.lifecycle !== 'draft' && r.version === head).length;
  return count > 0 ? { count, next: head + 1 } : null;
}
