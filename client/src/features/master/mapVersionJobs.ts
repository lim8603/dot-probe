import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

type MapVersion = components['schemas']['MapVersion'];
type MapVersionJob = components['schemas']['MapVersionJob'];

export const JOB_POLL_MS = 500;

/**
 * Waits for a background publish job. Publishing answers `202` with a job resource (ADR-028) and
 * the caller polls it; on completion the published version is fetched and returned, and a failure
 * surfaces the reason the server stored on the job.
 */
export async function awaitMapVersionJob(
  mapId: string,
  job: MapVersionJob,
  options: {
    /** Called after every poll with the status the server reports (drives the checklist). */
    onStatus?: (status: string) => void;
    /** Stops polling after unmount: returning `false` throws `cancelled`. */
    isAlive?: () => boolean;
    /** Message used when the job failed without a reason. */
    failedText: string;
  },
): Promise<MapVersion> {
  let current = job;
  while (current.status !== 'completed') {
    if (current.status === 'failed') {
      throw new Error(current.error ?? options.failedText);
    }
    await new Promise((resolve) => setTimeout(resolve, JOB_POLL_MS));
    if (options.isAlive && !options.isAlive()) throw new Error('cancelled');
    current = await apiClient.get<MapVersionJob>(`/maps/${mapId}/version-jobs/${job.id}`);
    options.onStatus?.(current.status);
  }
  if (!current.map_version_id) {
    throw new Error(options.failedText);
  }
  return apiClient.get<MapVersion>(`/maps/${mapId}/versions/${current.map_version_id}`);
}

/**
 * Origin of a version row, from facts the system records (ADR-065): the source version number for
 * a restore, otherwise the source format (DXF or PNG = import; probe-vec = blank frame or editor).
 */
export type MapVersionOrigin =
  | { kind: 'restored'; from: number }
  | { kind: 'import'; format: string }
  | { kind: 'blank' }
  | { kind: 'editor' };

export function originOf(version: Pick<MapVersion, 'source_format' | 'source_filename' | 'restored_from'>): MapVersionOrigin {
  if (version.restored_from != null) return { kind: 'restored', from: version.restored_from };
  if (version.source_format === 'probe-vec') {
    return version.source_filename === 'blank.probe-vec' ? { kind: 'blank' } : { kind: 'editor' };
  }
  return { kind: 'import', format: version.source_format };
}
