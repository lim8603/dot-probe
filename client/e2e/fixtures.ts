import { test as base, expect, type APIRequestContext } from '@playwright/test';
import { apiToken } from './helpers';

/**
 * 자동 뒷정리 픽스처 (#113, 이월 A3).
 *
 * **왜 필요한가.** 개발 DB 가 썩는 원인은 spec 이 게을러서가 아니라 제품의
 * 삭제 규칙 세 가지 때문이다 — 논리삭제(사용자, BR-SOL-05) · 단일 라이브
 * 보호(승격 솔루션, ADR-020/022) · 라벨 `RESTRICT`(조직·배경, ADR-030). 셋 다
 * 운영에서는 옳고, 공개 API 로는 우회할 방법이 없다. 그래서 누적은 **구조**다.
 *
 * 서버에 `test-support` cargo feature 로만 컴파일되는 강제 삭제 경로를 두고
 * (`servers/solution/src/test_support.rs`), 이 픽스처가 테스트가 만든 것을
 * 추적해 매 테스트 종료 후 그 경로로 치운다. 픽스처 teardown 이므로 **테스트가
 * 실패해도 정리는 돈다**.
 *
 * ```ts
 * import { test, expect } from './fixtures';
 *
 * test('...', async ({ page, cleanup }) => {
 *   const name = 'e2e-user';          // 고정 이름 — spec 마다 유일하게 (#115)
 *   cleanup.track('users', name);     // 만들기 전에 등재 — 실패해도 치워진다
 *   await cleanup.reclaim();          // 이전 실행이 죽으며 남긴 동명 행을 치운다
 *   ...
 * });
 * ```
 *
 * 이름에 `Date.now()` 를 붙이지 않는다 (#115, 이월 A9). 실행마다 이름이 달라지면
 * 같은 화면을 두 번 봐도 두 번째가 다른 화면이라, 시안 대조와 스크린샷 비교가
 * 사람 판별에 의존하게 된다. 타임스탬프가 있던 이유(죽은 실행의 잔재가 다음
 * 실행을 409 로 막는다)는 [`Cleanup.reclaim`] 이 없앤다.
 *
 * 서버가 feature 없이 떠 있으면 강제 삭제가 404 로 조용히 실패하고 우리는
 * 정확히 고치려던 상태로 되돌아간다. 그래서 `auth.setup.ts` 가 착수 전에
 * 엔드포인트 존재를 확인하고, 없으면 스위트 전체를 세운다.
 */

/** 강제 삭제를 지원하는 엔티티 — 경로 세그먼트는 공개 API 와 같다. */
export type TrackableEntity =
  | 'organizations'
  | 'users'
  | 'maps'
  | 'solutions'
  | 'robot-models'
  | 'robot-instances'
  | 'payloads'
  | 'payload-instances'
  | 'equipments'
  | 'equipment-types'
  | 'protocols'
  | 'job-templates'
  | 'sw-packages'
  | 'work-instructions';

interface EntityShape {
  /** `filter[...]` 로 조회 가능한 컬럼 — spec 이 아는 이름이 여기 담긴다. */
  readonly nameField: string;
  /**
   * 정리 순서(작을수록 먼저). 소유 관계를 거슬러 올라간다 — 솔루션이 배경보다
   * 먼저, 개체가 모델보다 먼저, 조직은 라벨을 떼면 끝이라 맨 마지막.
   */
  readonly order: number;
}

const ENTITIES: Record<TrackableEntity, EntityShape> = {
  solutions: { nameField: 'name', order: 10 },
  'work-instructions': { nameField: 'name', order: 20 },
  'job-templates': { nameField: 'name', order: 20 },
  'robot-instances': { nameField: 'serial_number', order: 20 },
  'payload-instances': { nameField: 'serial_number', order: 20 },
  equipments: { nameField: 'name', order: 20 },
  // 개체가 타입을 물고 있다(ADR-062 RESTRICT) — 타입은 모델과 같은 자리.
  'equipment-types': { nameField: 'name', order: 40 },
  'sw-packages': { nameField: 'name', order: 20 },
  maps: { nameField: 'name', order: 30 },
  'robot-models': { nameField: 'name', order: 40 },
  payloads: { nameField: 'name', order: 40 },
  // 규약은 조직이 소유한다 (ADR-063 RESTRICT) — 조직보다 먼저.
  protocols: { nameField: 'name', order: 60 },
  users: { nameField: 'username', order: 80 },
  organizations: { nameField: 'name', order: 90 },
};

/** 강제 삭제 경로 — 서버 `test-support` feature 가 켜져 있을 때만 존재한다. */
export function forceDeletePath(entity: TrackableEntity, id: string) {
  return `/api/v1/test-support/${entity}/${id}`;
}

interface TrackedItem {
  entity: TrackableEntity;
  name: string;
}

export interface Cleanup {
  /**
   * 이 테스트가 만든 것을 등재한다. **만든 직후에 부른다** — 뒤에서 부르면
   * 중간 실패가 그대로 잔재가 된다.
   */
  track(entity: TrackableEntity, name: string): void;
  /**
   * 등재된 이름 중 **이전 실행이 남긴 것**을 지금 치운다 (#115, 이월 A9).
   *
   * 고정 이름을 쓰는 spec 이 만들기 **전에** 한 번 부른다. teardown 은 테스트가
   * 실패해도 돌지만 프로세스가 죽거나 서버가 내려가면 못 돈다 — 그때 남은 행이
   * 다음 실행의 생성을 409 로 막는다. 이름에 타임스탬프를 붙이던 이유가 정확히
   * 그것이었고, 여기서 그 이유를 없앤다.
   *
   * 등재 순서가 아니라 **소유 순서**로 지운다(`run` 과 같은 경로) — 배경보다
   * 솔루션이 먼저다.
   */
  reclaim(): Promise<void>;
  /** 등재분을 지금 치운다(테스트 종료 시 자동 호출되므로 보통 불필요). */
  run(): Promise<void>;
}

/**
 * 이름으로 id 를 찾는다. 목록 필터가 `ILIKE '%v%'` 이므로 **정확 일치 재필터가
 * 필수**다 — `e2e-1` 로 조회하면 `e2e-17` 도 함께 온다(#111 SW 버전 계열에서
 * 같은 함정을 이미 만났다).
 */
async function resolveIds(
  request: APIRequestContext,
  token: string,
  entity: TrackableEntity,
  names: string[],
): Promise<string[]> {
  const { nameField } = ENTITIES[entity];
  const ids: string[] = [];
  for (const name of names) {
    const params = new URLSearchParams({
      page: '0',
      page_size: '100',
      [`filter[${nameField}]`]: name,
    });
    const res = await request.get(`/api/v1/${entity}?${params.toString()}`, {
      headers: { Authorization: `Bearer ${token}` },
    });
    if (!res.ok()) continue;
    const body = (await res.json()) as { items?: Array<Record<string, unknown>> };
    for (const item of body.items ?? []) {
      if (item[nameField] === name && typeof item.id === 'string') ids.push(item.id);
    }
  }
  return ids;
}

function createCleanup(request: APIRequestContext): Cleanup {
  const tracked: TrackedItem[] = [];
  let done = false;

  /** 등재된 이름을 소유 순서로 강제 삭제한다. 없으면 아무 일도 하지 않는다. */
  async function purge() {
      if (tracked.length === 0) return;

      const token = await apiToken(request);
      const byEntity = new Map<TrackableEntity, Set<string>>();
      for (const { entity, name } of tracked) {
        const names = byEntity.get(entity) ?? new Set<string>();
        names.add(name);
        byEntity.set(entity, names);
      }

      const ordered = [...byEntity.keys()].sort(
        (a, b) => ENTITIES[a].order - ENTITIES[b].order,
      );
      const failures: string[] = [];
      for (const entity of ordered) {
        const names = [...(byEntity.get(entity) ?? [])];
        const ids = await resolveIds(request, token, entity, names);
        for (const id of ids) {
          const res = await request.delete(forceDeletePath(entity, id), {
            headers: { Authorization: `Bearer ${token}` },
          });
          // 404 = 서버에 feature 가 없다. auth.setup 이 먼저 잡지만, 실행
          // 중간에 서버가 교체되는 경우까지 조용히 넘기지는 않는다.
          if (!res.ok()) failures.push(`${entity}/${id} → ${res.status()}`);
        }
      }
      // 정리 실패를 삼키면 우리가 고치려는 그 상태(모르게 쌓임)로 돌아간다.
      expect(failures, `강제 삭제 실패 — 개발 DB 에 잔재가 남았다`).toEqual([]);
  }

  return {
    track(entity, name) {
      tracked.push({ entity, name });
    },
    async reclaim() {
      await purge();
    },
    async run() {
      if (done) return;
      done = true;
      await purge();
    },
  };
}

export const test = base.extend<{ cleanup: Cleanup }>({
  // 두 번째 인자는 위치 인자라 이름이 자유다. Playwright 관례인 `use` 로 두면
  // eslint 의 react-hooks 규칙이 React `use` 훅으로 읽어 error 를 낸다.
  cleanup: async ({ request }, provide) => {
    const cleanup = createCleanup(request);
    await provide(cleanup);
    // 픽스처 teardown 은 테스트 실패 시에도 실행된다 — 실패한 테스트가 남긴
    // 것이야말로 가장 확실한 잔재다.
    await cleanup.run();
  },
});

export { expect };
