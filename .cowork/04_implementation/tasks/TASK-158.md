# TASK-158 — 시뮬레이션 작업 도메인 (예약 편집 + SyncSimulation)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-158 |
| 관련 Milestone | MS-008 (오더 축) · MS-007 (오더 시뮬 뷰 편집 표면) |
| 관련 ADR | **ADR-043** (시뮬레이션 작업 도메인) · ADR-039 (Sync 관용구) · ADR-041 (서버 간 신원) |
| 담당 | Forge(서버) + Lux(클라) |
| 상태 | **Planned (#133 신설 — Master 선택: 이번 세션 = 설계·계획, 구현은 다음 세션)** |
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

**⓪ 계약 실사 (착수 첫 작업)**
- 현 `Schedule`/예약 필드 **전수 목록화** → DB 스키마 확정(ADR-043 초안 = 헤더+행 2테이블).
- `ORDER_SIM_SCHEDULE` 파일 거취 결정 — E2E·데모 시드가 이 파일을 쓰는 곳 전수 실사 후
  (후보: dev 폴백 유지 vs 시드 전환 후 폐기). **여기서 Master 확인 1건 예상.**

**① Solution 도메인 + API**
- 마이그레이션: `simulation_jobs`(솔루션 FK · 실행 설정) + `simulation_reservations`(행 단위).
- CRUD API — 변이 = Developer/Administrator(IA-Q9 등급) · ETag/If-Match(기존 관용구) · audit.
- 게이트: 실DB 통합 테스트(전용 DB, A10 관용구).

**② `SyncSimulation` — Solution → order-sim push**
- 전체 스냅샷 + 해시 no-op + 저장 시 자동 push + `POST /solutions/{id}/sync-simulation` 재시도(ADR-039 동형).
- 페이로드에 `solution_id` — order-sim 이 보유(**B33 ⓐ 종결**). 파일 로더는 수신 스냅샷으로 대체.
- **push 는 `Running(Simulation)` 만** — 라이브 솔루션은 보내지 않는다(구조적 차단, B33 첫 절반).
- 신원 = ADR-041 관용구. order-sim 기동 배너가 **소속·예약 수를 말한다**(#132 포트 배너 교훈).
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
| R1 | `ORDER_SIM_SCHEDULE` 폐기가 E2E·데모 시드를 부순다 | ⓪에서 소비처 전수 실사 → 거취는 Master 확인 후 |
| R2 | 실행 중 예약 교체의 의미(진행 중 발행·경과 시계와의 관계) | 스냅샷 적용 시점 규칙을 ②에서 명시(후보: 다음 발행 판정부터 — 진행 중 오더는 건드리지 않는다) |
| R3 | 시뮬 설정(rate·seed)이 env 와 DB 양쪽에 살면 드리프트 | DB 를 SSOT 로, env 는 미소속 기동의 폴백으로만 — 배너가 출처를 말한다 |
