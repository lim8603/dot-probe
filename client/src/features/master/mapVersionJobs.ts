import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

type MapVersion = components['schemas']['MapVersion'];
type MapVersionJob = components['schemas']['MapVersionJob'];

export const JOB_POLL_MS = 500;

/**
 * 배경 발행은 `202` + 작업 리소스이고(ADR-028 §7) 호출자가 그 작업을 폴링한다.
 * 임포트 위저드와 「+ 추가」(빈 배경)가 같은 폴링을 쓴다 — 완료되면 발행된 버전을
 * 읽어 돌려주고, 실패는 서버가 작업에 적어 둔 사유를 그대로 올린다.
 */
export async function awaitMapVersionJob(
  mapId: string,
  job: MapVersionJob,
  options: {
    /** 서버가 보고한 단계가 바뀔 때마다(체크리스트 표시용). */
    onStatus?: (status: string) => void;
    /** 언마운트 뒤 폴링을 끊는다 — `false` 를 돌려주면 `cancelled` 로 던진다. */
    isAlive?: () => boolean;
    /** 작업이 실패했는데 사유가 비어 있을 때의 문구. */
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
 * 버전 행의 「출처」 — 기계가 아는 사실만(ADR-065 Amendment 1 결정 7):
 * 복원이면 원본 번호, 아니면 소스 포맷이 말한다(DXF/PNG = 임포트 · probe-vec =
 * 빈 배경 프레임 또는 편집기).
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
