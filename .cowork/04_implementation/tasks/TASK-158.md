# TASK-158 — 시뮬레이션 작업 도메인 (예약 편집 + SyncSimulation)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-158 |
| 관련 Milestone | MS-008 (오더 축) · MS-007 (오더 시뮬 뷰 편집 표면) |
| 관련 ADR | **ADR-043** (시뮬레이션 작업 도메인) · ADR-039 (Sync 관용구) · ADR-041 (서버 간 신원) |
| 담당 | Forge(서버) + Lux(클라) |
| 상태 | **In Progress (#135 — ⓪ 완료·새 구조 4건 Master 승인, ① 착수)** |
| 의존 | ADR-043 · B33 ⓐ(동반 종결) · #131 RunControl(선재) |
| 발원 | #132 Master 실화면(*"예약 편집이 없다"*) + 설계 답(*"시뮬레이션 작업 도메인, 참조키=솔루션"*) + #133 형상 확인(*"시뮬레이션 솔루션일 경우 오더 시뮬레이터한테 전송하여 시작"*) |

---

## 개요

order-sim 의 예약·실행 설정을 Solution DB 의 1급 도메인(참조키 = 솔루션)으로 올리고,
`SyncSimulation`(전체 스냅샷 + 해시 no-op, ADR-039 동형)으로 **재시작 없이** 반영한다.
오더 시뮬 뷰의 예약 목록(#124 읽기 전용)이 편집 표면이 되고, order-sim 은 처음으로
자기 솔루션을 안다(**B33 ⓐ 종결**). push 는 `Running(Simulation)` 솔루션에만 —
B33 차단의 첫 절반이 구조로 성립한다.

## 현 형상 (#132~#133 실사)

| 지점 | 내용 |
|------|------|
| 예약 자료구조 | order-sim `Schedule` — **이미 전부 있다**(#132: 막힌 것은 저장 위치뿐). `ORDER_SIM_SCHEDULE` JSON 파일 기동 시 1회 로드 |
| 실행 설정 | env(`ORDER_SIM_RATE` · `ORDER_SIM_SEED` · `ORDER_SIM_CANCEL_RATE`) — 파일과 같은 1:1 |
| 제어 | #131 RunControl(시작/정지/리셋, HTTP) + `GET /state` — **내용 변경 경로는 없다** |
| 소속 | 없음(B33 ⓐ — `FLEET_GRPC_URL` 로 붙어 쏠 뿐, 어느 솔루션인지 모른다) |
| 화면 | 오더 시뮬 뷰 예약 목록 = `GET /state` 실데이터 **읽기 전용**(#124) |
| 역할 | order-sim 표면 = Developer/Administrator, 읽기·제어 동일 등급(IA-Q9, #131) |

## 슬라이스 (구현 순서)

**⓪ 계약 실사 — ✅ 완료(#135, Master 4건 승인)**
- `Schedule` 전수 = name·origin·destination·payload_type·period_secs·jitter_secs·
  priority·limit·paused·extra_json(ADR-036)·steps[]{kind,target}(ADR-037) →
  2테이블 확정 + **잡 = 솔루션당 N개 + 활성 1**(시나리오 보관, push 는 활성 잡만).
- `ORDER_SIM_SCHEDULE` = **미소속 폴백 강등**(소속 수신 시 무시·배너가 출처 명시).
  실사: E2E 는 order-sim 을 안 띄우고 `/state` 가로챔 — 무영향. 실소비처 = 러너 env ·
  deploy 런북 · 예제 JSON · 로케일 문구 3언어.
- **proto = `probe.ordersim` 신설**(`probe.simulation` 은 MS-006 로봇 시뮬 선점) —
  order-sim 이 처음으로 gRPC 서버(mTLS, ADR-041).
- **`FLEET_MAX_LIVE_ORDERS` 설정 승격 동반**(ADR-034 명명 선재 — 300대에서 하드코딩
  200 은 로봇 수보다 작은 가드).
- **재현성 시간축**: 적용 = 다음 발행 판정부터 + `Publication`·`/state` 에
  `snapshot_hash` 기록(재현 = seed + hash). 300대 스트레스 판정 = ADR-043 §300대 전제.

**① Solution 도메인 + API — ✅ 완료(#135)**
- 마이그레이션 0028: `simulation_jobs`(솔루션 FK CASCADE · `active` · rate/seed/cancel_rate
  + CHECK 4종) + `simulation_reservations`(행 단위 · `position` = 표시 순서이자
  **발행 결정론의 일부** — 시드 RNG 가 예약 순서대로 소모). 활성은 솔루션당 최대
  1(부분 유니크 인덱스 — activate 가 형제 강등을 한 트랜잭션으로, 경합만 409).
- CRUD + activate/deactivate + 예약 중첩 라우트. **읽기까지** Dev/Admin
  (`require_simulation_domain` — IA-Q9 읽기·제어 동일 등급이라 `master` 그룹 밖).
  ETag/If-Match · 전 변이 audit(같은 트랜잭션) · 422 는 order-sim `ScheduleError`
  사상 + 스텝 kind 닫힌 어휘(무명 kind 가 조용히 move 로 접히는 구멍을 편집
  표면에서 차단) + ADR-036 extra_json 객체 규칙.
- `FLEET_MAX_LIVE_ORDERS` 승격 완료 — `FleetCore::set_max_live_orders` + env +
  기동 배너(`order intake: up to N live orders`) + 가드 크기 결정론 테스트(1이면
  QueueOverflow, 올리면 같은 부하 수용).
- 게이트: simulation_jobs 통합 7/7(불변식·순서·422·읽기 게이트 음성 대조
  Operator/Manager·감사·CASCADE) · authz_sweep 인벤토리 8건 등재 · solution 전
  스위트 그린 · fleet 그린 · clippy 0 · fmt 0 · openapi.json+generated.ts 재생성
  (tsc 0 · eslint 0 err · vitest 192).

**② `SyncSimulation` — Solution → order-sim push**
- `proto/ordersim.proto`(`probe.ordersim`) 신설 — order-sim gRPC 서버(mTLS, ADR-041).
- 전체 스냅샷 + 해시 no-op + 저장 시 자동 push(**활성 잡만**) + `POST /solutions/{id}/sync-simulation` 재시도(ADR-039 동형).
- 페이로드에 `solution_id` — order-sim 이 보유(**B33 ⓐ 종결**). 파일 로더는 **미소속 폴백으로 강등**(수신 시 무시, 배너가 출처를 말한다).
- **적용 = 다음 발행 판정부터**(진행 중 오더 불변) · `Publication`·`/state` 에 유효 `snapshot_hash` 기록(재현 = seed + hash, BR-004).
- **push 는 `Running(Simulation)` 만** — 라이브 솔루션은 보내지 않는다(구조적 차단, B33 첫 절반).
- order-sim 기동 배너가 **소속·예약 수·설정 출처를 말한다**(#132 포트 배너 교훈).
- 게이트: 해시 no-op · 라이브 제외 · 재시도 단위 테스트 + 실환경 저장→반영(재시작 0회).

**③ 클라 — 예약 편집 표면**
- 오더 시뮬 뷰 예약 목록 → 행 편집·추가·삭제(시안 `OrderSimulation.dc.html` 의 예약 영역 대조 선행).
- 저장 → Solution API → push → `GET /state` 반영 확인이 화면에서 닫힌다.
- 게이트: vitest + E2E(편집→반영 관통, 라이브 솔루션에서 편집 표면 부재).

**④ 마감**
- ADR-043 Accepted 전환 · `deploy/README.md` 갱신(env 의 거취 포함) · B33 ⓐ 종결 표기 ·
  이월 표 갱신(예약 편집 = #132 Master 지적 해소).

## 수락 기준

1. 예약을 화면에서 편집·저장하면 **order-sim 재시작 없이** 다음 발행에 반영된다.
2. order-sim 이 자기 `solution_id` 를 알고 배너·`/state` 로 말한다(B33 ⓐ).
3. 라이브 솔루션에는 push 가 가지 않는다(음성 대조 테스트).
4. 발행 재현성 유지 — 같은 시드·같은 예약이면 같은 발행(BR-004, #131 리셋 계약 그대로).

## 리스크 / 확인 필요

| # | 항목 | 대응 |
|---|------|------|
| ~~R1~~ | ~~`ORDER_SIM_SCHEDULE` 폐기가 E2E·데모 시드를 부순다~~ **해소(#135 ⓪)** — E2E 는 order-sim 을 안 띄운다(`/state` 가로챔). 거취 = 미소속 폴백 강등(Master 승인) | |
| ~~R2~~ | ~~실행 중 예약 교체의 의미~~ **결정(#135)** — 다음 발행 판정부터, 진행 중 오더 불변 + `snapshot_hash` 저널 기록 | |
| ~~R3~~ | ~~env·DB 이중 SSOT 드리프트~~ **결정(#135)** — DB 가 SSOT, env·파일은 미소속 폴백으로만, 배너가 출처를 말한다 | |
