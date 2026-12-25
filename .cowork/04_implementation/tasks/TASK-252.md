# TASK-252 — 현장 정책 편집기 (솔루션 정책 옵션을 콘솔에서 고른다)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#485)** — S0 Done #475 · S1 Done #477 · **S2 Done #485** = 50 대 기준선 판 050b 매니페스트(`storages/bench/run-050b/manifest.json`)에서 관제 적용 정책 = 시드 솔루션 정책(같음 · `ignored` 0 · 솔루션 `58e5d3b0`) · 폼 저장은 S1 e2e |
| Milestone | MS-007 Solution Client |
| 담당 | 계약 · Solution · 관제 = Forge(메인) · 콘솔 화면 = Lux · 검증 = Sage |
| 근거 | 조사 = 세션 로그 #470 「옵션 ↔ GUI 조사 결과」(Master 「지금까지 옵션처리하라고 했던 게 GUI 에도 전부 반영된 것인지 조사」 → 「좋아, 신설해」) · 솔루션 정책 파서 = `servers/fleet/src/site_policy.rs` · 지금 화면 = `client/src/features/solution/SolutionDetailView.tsx`(「정책」 탭 = JSON 원문 입력) |
| 연결 | ADR-103 D5 · D9(`traffic.laden` · `traffic.reroute_after_s` · `traffic.give_way_to`) · ADR-095(`charge.when_done`) · ADR-104(`work.when_done`) · ADR-037(`order_targets`) · ADR-035 · TASK-169(`payload_hold`) · TASK-214 B1(서버 설정 `clock.*` — 이 Task 밖) · `interface_contract.md` 옵션 표 |

## 1. 왜

Master 가 「옵션으로」 지시한 현장 옵션 일곱(그중 `traffic.laden` 은 「옵션으로 두고 **UI 에서 설정**」 · #367)이 콘솔에 칸이 없다. 바꾸는 길은 초안 솔루션의 「정책」 탭에 JSON 원문을 타이핑하는 것뿐이고(문법만 검사), 라이브 솔루션은 원문만 보인다. 옵션을 만들 때마다 콘솔 몫을 「디자인 요청으로 뒤에」 미뤘는데 Task 에 등재하지 않았고, #439 에 디자인 캔버스 왕복을 내린 뒤로는 그 요청 경로도 없어졌다.

계약도 비어 있다: OpenAPI 의 `policy_json` 은 스키마 없는 `{}`(생성 타입 `unknown`)라 화면이 폼을 만들 근거가 없고, Solution 은 저장 때 키 · 값을 검사하지 않아 오타가 관제의 인계(InitFleet) 거절 때에야 드러나며, 관제 API 는 지금 적용된 값을 보여 주지 않는다.

## 2. 대상 옵션 (조사 #470 기준)

| 키 | 값 · 기본 | 지시 |
|---|---|---|
| `payload_hold.min_grade` | `L1` · `L2` · `L3` · 기본 `L2` | #216 · #217 |
| `payload_hold.exception_report` | `silent` · `notify` · 기본 `silent` | #216 |
| `payload_hold.on_stop` | `inherit` · `wait` · 기본 `inherit` | #217 |
| `order_targets` | `id` · `auto` · 기본 `auto` | #241 |
| `charge.when_done` | `wait_node` · `stay` · 기본 `wait_node` | #313 |
| `work.when_done` | `wait_node` · `stay` · 기본 `wait_node` | #375 |
| `traffic.reroute_after_s` | 정수 초 ≥ 0 · 기본 0 | #379 |
| `traffic.laden` | `gives_way` · `holds` · 기본 `gives_way` | #367 「UI 에서 설정」 |
| `traffic.give_way_to` | `wait_node` · `free_node` · 기본 `free_node` | #470(구현 = ADR-103 D5 고침과 함께 · 이 Task 착수 전에 들어오면 같이 싣는다) |
| 정상 정지 때 시작 안 한 작업(지금 `FLEET_STOP_UNSTARTED` 환경변수 · `cancel` · `hold`) | 정책으로 옮김 · 기본 `cancel` | #216 S1 「관제 옵션」 — 같은 성격인 `payload_hold.on_stop` 과 한 층에 |
| 재시작 때 부팅 격리 켜고 끄기(지금 `FLEET_RESTART_QUARANTINE` 환경변수) | 정책으로 옮김 · 기본 = 지금 기본 | #219 R12b 「솔루션 정책 옵션」 승인 — Lux #468 ⑦ 이 찾음 · 위 줄과 같은 조각 |

**층 판정 승인(Master #468 「그래 그렇게 진행해」 · Lux 로그 002 ⑦ 끝 줄)** — aging = 관제 설정 · 충전 문턱 · 조기 종료 = 솔루션 정책(이 표에 더함) · 큐 오더 복구 = 배포 값 + ADR-051 문구 정리 · `ia_map.md` 의 `/settings` = 「시스템 설정」. S0 가 이 판정대로 키를 옮긴다.

아직 코드가 없는 정책 옵션 둘(회피 · 통행 방향 = TASK-134 S19 · 확인 버퍼 방문 = TASK-217 S3)은 각 Task 조각에 콘솔 몫을 적는다(원장 규칙 #470). 층 판정 셋(aging · 충전 문턱 · 조기 종료 · 큐 오더 복구)과 `/settings` 를 IA 지도(`ia_map.md`)의 「사용자 설정」과 맞추는 문제의 권고 = Lux 세션 로그 session_2026-11-21_002.md ⑦(S0 입력).

밖에 두는 것: 서버 설정 `clock.*` · `server.name` · 호스트 시계 관리(= TASK-214 B1) · 배포 조율값 `FLEET_*`(주소 · 원장 · 이중화 · 경로 비용 — 운영자 옵션이 아님) · 경로 창 크기 N(ADR-103 D2 「현장 옵션(콘솔)」인데 코드 상수 — S0 에서 옵션으로 올릴지 ADR 문구를 고칠지 정한다).

## 3. 조각

- **S0 계약(메인)** — 설계 안 = [TASK-252_S0_contract.md](../../03_design_artifacts/design_notes/TASK-252_S0_contract.md)(#472 · 정본 = `probe-fleet-interface` · 알 수 없는 키 = 작성 때 거절 · 인계 때 받되 알림 · 충전 문턱 · 조기 종료 · `FLEET_STOP_UNSTARTED` · `FLEET_RESTART_QUARANTINE` 를 정책으로 · `GET /policy/applied` · 시드가 정책을 씀 · 판 매니페스트)
  - **Done #475** — 계약 `probe-fleet-interface` `policy`(정본 · 엄격 / 관대 읽기 · `openapi` 선택 기능) · 관제 적용(`AppliedPolicy` · 충전 문턱 셋 · 정지 동작 · 무시한 키 알람 `fleet_policy_keys_ignored`) · 원장 `fleet_runs.applied_policy`(0018 · 다음 기동의 격리 판단) · Solution 저장 검사 422 · 게이트 `policy_valid`(막음) · `policy_keys_known`(권고) · `GET /policy/applied` · 시드 `[policy]` → 번들 → `seed_reference.py` · 조기 종료 셋 중 ③ 만(①② = TASK-215 S13) · 판 매니페스트 도구 = Pulse(TASK-220 S4 ①) · 다듬은 것 = 설계 안 §3A · 상세 = 세션 로그 #475.
  - 정책 구조를 한 곳에서 정의한다 — 관제 `site_policy.rs` 의 어휘 · 기본값이 정본이고, Solution 저장 검사 · OpenAPI 스키마 · 콘솔 폼이 그것을 읽는다(같은 규칙을 두 번 쓰지 않는다 · 공유 크레이트로 옮기거나 스키마를 생성).
  - Solution: 정책 저장(초안 갱신 · 승격) 때 관제와 같은 파서로 검사해 어휘 밖 키 · 값을 400 으로 거절(지금은 인계 때에야 드러남) · 알 수 없는 최상위 키의 처리(거절 / 경고)도 여기서 정한다.
  - OpenAPI: `policy_json` 에 스키마(키 · 어휘 · 기본값 · 설명) → `npm run gen:api` 생성물 같은 커밋.
  - 관제: 적용 중인 정책(기본값을 채운 결과)을 읽는 REST → `gen:api:fleet`.
  - `FLEET_STOP_UNSTARTED` → 정책 키로 옮김(환경변수는 한 판 동안 정책이 없을 때의 기본값으로만 읽고 경고 · 다음 판에 걷음).
  - `interface_contract.md` 옵션 표를 전체로 갱신 · 코드 주석의 「payload-hold options」 문구 정리.
- **S1 콘솔(Lux)**
  - 「정책」 탭 = 옵션별 폼(선택지 · 기본값 표시 · 한 줄 설명 · 단위) · 초안에서만 편집 · 라이브는 같은 폼을 읽기 전용으로 + 관제가 적용 중인 값.
  - JSON 원문은 「고급」 보기로 남김(폼에 없는 키를 보여 주는 자리).
  - 저장 거절(400) 사유를 칸 옆에 · 세 언어 문구.
  - 매니페스트 「정책 · 규칙 N 건」을 최상위 키가 아니라 옵션 수로.
- **S2 확인**: e2e = 초안에서 옵션을 바꿔 저장 → 승격 → 관제가 그 값으로 인계 받음(적용 값 REST) · 어휘 밖 값 저장 거절 · vitest 폼 단위.
  - #478: S1 에서 된 것 = 어휘 밖 값 저장 거절 · 폼 단위 vitest · 솔루션 e2e(Lux). 남은 끝에서 끝(승격 → 관제가 그 값으로 인계)은 실관제가 필요 → 메인이 Pulse 판(매니페스트가 `GET /policy/applied` 를 기록)에서 확인 · `boot_quarantine` 칸 = 리뷰 2026-11-22 002 R6 `c647eee4`.

## 4. 확인 (끝났다고 말할 조건)

- 표 2 의 키가 모두 콘솔 폼에 있고, 저장 · 승격 · 관제 적용 값이 끝에서 끝으로 같다(e2e).
- 어휘 밖 값은 저장 때 거절된다(인계 때가 아니라).
- 앞으로 옵션을 만드는 Task 는 같은 Task 에 콘솔 몫 조각을 둔다(`task_registry.md` 규칙 · #470).
