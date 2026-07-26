import { useCallback, useEffect, useRef, useState } from 'react';
import { apiClient, buildPageQuery } from '../../api/client';
import type { components } from '../../api/generated';
import type { Pose } from './fleetTypes';

type RobotInstance = components['schemas']['RobotInstance'];
type UpsertRobotInstance = components['schemas']['UpsertRobotInstance'];

/**
 * 초기 위치(시드 pose)의 **영속 저장소** — 관제와 기준정보를 하나로 잇는다 (#113, A4-b).
 *
 * 이 훅이 생기기 전까지 초기 위치 지정은 두 벌이었고 양쪽 다 반쪽이었다:
 * 기준정보 로봇 상세의 `seed_pose` 는 저장되지만 **아무도 읽지 않았고**(0021
 * 마이그레이션 주석이 "소비처 = 관제 맵"이라 적어 두었으나 그 소비처가 없었다),
 * 관제의 입력 폼은 화면에는 반영되지만 **새로고침하면 사라졌다**.
 *
 * 두 화면이 가리키는 로봇을 잇는 열쇠는 **serial number** 다 — 기준정보는
 * `robot_instances.serial_number`, 관제는 `FleetUpdate.robots[].serial_number`
 * (#109 B3 해소분). 관제의 runtime `robot_id` 는 Fleet 이 발급하는 것이라
 * 기준정보 쪽에 존재하지 않는다.
 *
 * ## PUT 은 전체 교체다
 *
 * `UpsertRobotInstance` 는 PATCH 가 아니다(`coding_convention` §PUT 의미론) —
 * 필드를 빼고 보내면 **지워진다**. #112 에서 E2E 의 동시 수정 PUT 이 정확히
 * 그렇게 조직 라벨을 날렸다. 그래서 저장 전에 항상 최신 인스턴스를 다시 읽어
 * 나머지 필드를 그대로 실어 보내고, 그때 받은 `ETag` 를 `If-Match` 로 건다.
 */

export interface SeedPoseEntry {
  instanceId: string;
  serialNumber: string;
  pose: Pose | null;
}

/** `seed_pose` 는 계약상 `unknown`(utoipa 가 타입 없는 description 만 낸다) — 실제 모양을 여기서 좁힌다. */
function toPose(value: unknown): Pose | null {
  if (typeof value !== 'object' || value === null) return null;
  const { x, y, theta } = value as Record<string, unknown>;
  if (typeof x !== 'number' || typeof y !== 'number' || typeof theta !== 'number') return null;
  return { x, y, theta };
}

export interface SeedPoseStore {
  /** serial → 저장된 시드. 로딩 전에는 빈 맵. */
  entries: Map<string, SeedPoseEntry>;
  /** 저장/삭제 중인 serial (버튼 잠금용). */
  saving: string | null;
  /** 마지막 저장 실패 메시지 — 조용히 삼키면 "지정했는데 다음에 없다"가 된다. */
  error: string | null;
  save: (serialNumber: string, pose: Pose | null) => Promise<boolean>;
}

export function useSeedPoses(enabled: boolean): SeedPoseStore {
  const [entries, setEntries] = useState<Map<string, SeedPoseEntry>>(new Map());
  const [saving, setSaving] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // 저장 직후 목록을 다시 훑지 않도록 최신 상태를 ref 로도 들고 있는다.
  const entriesRef = useRef(entries);
  entriesRef.current = entries;

  useEffect(() => {
    if (!enabled) return undefined;
    const controller = new AbortController();
    void (async () => {
      try {
        // 페이지당 100 이 상한이라(`page.rs` MAX_PAGE_SIZE) 넘치면 이어 읽는다.
        const collected = new Map<string, SeedPoseEntry>();
        for (let page = 0; ; page += 1) {
          const query = buildPageQuery({ page, pageSize: 100 });
          const body = await apiClient.get<{ items: RobotInstance[] }>(
            `/robot-instances${query}`,
            { signal: controller.signal },
          );
          const items = body.items ?? [];
          for (const item of items) {
            collected.set(item.serial_number, {
              instanceId: item.id,
              serialNumber: item.serial_number,
              pose: toPose(item.seed_pose),
            });
          }
          if (items.length < 100) break;
        }
        setEntries(collected);
      } catch {
        // 하이드레이션 실패는 화면을 세우지 않는다 — 시드가 안 보일 뿐 관제는
        // 실측으로 계속 돈다. 저장 실패와 달리 사용자가 방금 한 행동이 아니다.
      }
    })();
    return () => controller.abort();
  }, [enabled]);

  const save = useCallback(async (serialNumber: string, pose: Pose | null) => {
    const entry = entriesRef.current.get(serialNumber);
    if (!entry) {
      // 관제에는 있는데 기준정보에 없는 로봇 — 시뮬레이터가 만든 것이거나
      // 아직 등록되지 않은 개체다. 시드를 걸 자리가 없으니 정직하게 말한다.
      setError(`unregistered:${serialNumber}`);
      return false;
    }
    setSaving(serialNumber);
    setError(null);
    try {
      // 최신 상태 + ETag 를 다시 읽는다. PUT 이 전체 교체라, 목록을 읽은
      // 시점의 낡은 사본을 되돌려 보내면 그 사이의 변경을 덮어쓴다.
      const current = await apiClient.getWithMeta<RobotInstance>(
        `/robot-instances/${entry.instanceId}`,
      );
      const body: UpsertRobotInstance = {
        model_id: current.data.model_id,
        serial_number: current.data.serial_number,
        capabilities_override: current.data.capabilities_override,
        capability_params_override: current.data.capability_params_override,
        organization_id: current.data.organization_id ?? null,
        seed_pose: pose,
      };
      const saved = await apiClient.putWithMeta<RobotInstance>(
        `/robot-instances/${entry.instanceId}`,
        body,
        { ifMatch: current.etag ?? undefined },
      );
      setEntries((prev) => {
        const next = new Map(prev);
        next.set(serialNumber, {
          instanceId: saved.data.id,
          serialNumber: saved.data.serial_number,
          pose: toPose(saved.data.seed_pose),
        });
        return next;
      });
      return true;
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      return false;
    } finally {
      setSaving(null);
    }
  }, []);

  return { entries, saving, error, save };
}
