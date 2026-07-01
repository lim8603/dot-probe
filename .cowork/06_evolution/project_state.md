# 프로젝트 상태 (Project State)

> 공유 상태 인덱스 — 다음 세션의 AI가 가장 먼저 읽는 프로젝트 현재 상태 요약

---

## 현재 상태 요약

### 핵심 필드

| 항목 | 내용 |
|------|------|
| 프로젝트 | Probe |
| 프로젝트 유형 | Greenfield(신규) |
| 팀 구성 | 확정팀 |
| 팀 규모 | 소규모(1인 + AI 3역할) |
| 협업 모드 | Active(Task 할당 완료) |
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | **MS-005 Fleet Server MVP — Done (9/9, #073)** — 관제 서버(ADR-015 Dual-Loop + Robot Session Actor). Task 범위 TASK-044~051 + 104 전부 Done. **TASK-051 Fleet Server E2E Done(#073, Sage Review Pass) → MS-005 MVP 종결.** 다음 활성 Milestone 선정 대기(MS-007 Solution Client / MS-011 External Integration 등 dep MS-005 unblock). |
| 활성 Task | **없음 (MS-005 종결, 다음 Milestone 선정 대기)** — ──── **TASK-051 Done(#073, Review Pass):** `servers/fleet/tests/e2e.rs` E2E 10종(sync 5 + async 5)을 양 런타임(FleetServer/FleetRuntime)으로 검증 — 충전 사이클·미션 완주·미션+충전 동시·zone 경합·미션 취소. 62 tests(52 lib + 10 e2e), clippy 0, fmt clean. ──── **TASK-104 Done (Part A/B/C/D, #072):** A `ports/probe-charger`(`aa2836f`)/B RSK-010 expected_interlock(`00f1b53`,Closed)/C RSK-012 max_regen_accel+ADR-005 Amendment #4(`9313e94`,Closed)/**D(#072) FleetCore 전용 에너지 정책**(charger 레지스트리+ChargeAssignment 상태머신: 저SoC→reserve→dock→charge→SoC목표→release→복귀, sim charge 거동, 커널 ChargingStarted/Completed). |
| 상태 | **Green** — MS-005 Fleet Server MVP 종결(9/9, #073). 활성 Task 없음, 다음 Milestone 선정 대기(MS-007 Solution Client 유력). **과거 세션 누적 서사(#033~#073)는 [state_archive.md](state_archive.md) 참조.** |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-07-01 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-07-01_001.md (#074) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |

- `프로젝트 유형`: `Greenfield(신규)` / `Brownfield(기존)`
- `팀 구성`: `1인` / `확정팀` / `사전배분`
- `팀 규모`: `1인` / `소규모(2~5)` / `중규모(6~15)` / `대규모(16+)`
- `협업 모드`: `Inactive(준비 중)` / `Active(Task 할당 완료)`
- `현재 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Green` / `Yellow` / `Red`
- `활성 Intent`, `활성 Milestone`, `활성 Task`는 현재 실제 ID를 적고, 없으면 `없음`으로 적는다.
- `마지막 갱신자`: `Human` / `AI`
- `참조 세션 로그`: 최신 `session_YYYY-MM-DD_NNN.md`

### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase — MS-005 Fleet Server MVP 종결 (Green).** #073 TASK-051 Fleet Server E2E Done(Sage Review Pass) → MS-005 9/9 완료. #074 `.cowork` 다이어트 완료(project_state 119KB→22KB·my_state 89KB→5KB, 과거 서사 `state_archive.md` 이관, ADR-013 구 트리 정리, 포인터 가이드 업그레이드). **다음 시작점 = MS-007 Solution Client 착수(새 세션).** 과거 세션 누적 서사는 [state_archive.md](state_archive.md).

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **현재:** 활성 Task 없음 — MS-005 종결(#073), #074 `.cowork` 다이어트 완료. **다음 = MS-007 Solution Client 착수(새 세션).**
- **직전 완료 스트림:** MS-005(TASK-044~051+104, Fleet Server) · MS-003(TASK-014~019, Solution Server) · MS-010(TASK-081~089+107~110, Device/Attachment) · MS-004 Infra(TASK-123A~H clippy drift 종결).
- **상세 이력은** [state_archive.md](state_archive.md) + 각 세션 로그 / `04_implementation/task_registry.md` / `milestones/MS-*.md` **로 이관.**

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| **TASK-051** | **Fleet Server E2E 테스트** | Sage | **Done (#073, Review Pass)** | 2026-06-30 | `servers/fleet/tests/e2e.rs` 10종(sync 5 + async 5) 양 런타임 검증 — 충전 사이클·미션·zone 경합·취소. **→ MS-005 MVP 9/9 종결.** |
| **TASK-104** | **ChargerPort + 충전 스케줄링 (Fleet 배정→충전→복귀)** | Forge | **Done (Part A/B/C/D, #072)** | 2026-06-30 | 종결 — Part D FleetCore 전용 에너지 정책(charger 레지스트리+ChargeAssignment 상태머신, sim charge, 커널 ChargingStarted/Completed). RSK-010·012 Closed. 실드라이버(FINETECH/In2Power)는 후속 |
| **TASK-128** | **Architecture Refactoring (Probe Variant Hexagonal 룰북 정합화)** | Master + Forge + Sage | **Done (#062, Review Pass)** | 2026-06-15 | 종결 — ADR-016 룰북 + robot 슬라이스 검증 + ADR-001/004/006/013 hard reset + 6 ports 이주 + plugins 3종 + fleet-interface rename + 보류 milestone 문서 정합화. 잔여 22 크레이트 이주는 E2 Strangler Fig per-MS |
| TASK-127A | 긴급 스프린트 — Deferred Decision Audit | Forge + Sage | Done (2026-04-25 #058) | 2026-04-25 | 산출물 보존 (`deferred_decisions_inventory.md`, 6 entries). TASK-128 룰북 결정 시 재참고 |
| TASK-127B | 긴급 스프린트 — Deferred Decision Resolution | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | B0/B1/B4 산출물 보존 (Rule 1+2, TASK-081D stale 정리, slot_common 메모리). B2/B3/B5 미실행. 룰북 확정 후 재흡수 |
| TASK-127C | 긴급 스프린트 — Device Crate Architecture Hard Reset | Forge + Sage | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 4단 동치 예외 정책 (probe-device 12 port) 자체가 룰북 결정 항목 |
| TASK-127D | 긴급 스프린트 마무리 — TASK-086 DeviceFactory | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | 2026-04-25 | 룰북 확정 후 MS-010 Phase 3 재계획 시 본 작업 재정의 |

- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`을 사용한다.
- `담당`, `상태`, `마지막 갱신일`, `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점
> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

**#073 종결: MS-005 Fleet Server MVP 9/9. #074 종결: `.cowork` 다이어트 완료.**

**다음 시작점(새 세션 #075) = MS-007 Solution Client 착수 — 얇은 수직 슬라이스부터.** dep MS-005 충족(unblock). 첫 목표는 6뷰 전부가 아니라 **백엔드 스택을 처음으로 한 줄로 꿰는 가장 얇은 슬라이스**(예: fleet WS/gRPC → 실시간 로봇 위치 1뷰 렌더). 공백 뒤 "보이는 결과"로 모멘텀 회복 + RSK-010/RV-103-02(UI 소비로 풀리는 항목) 착수 가능. (대안 MS-011 External Integration은 추가 백엔드 배관이라 후순위 권장.) 참조: `04_implementation/milestones/MS-007_Solution_Client.md`.

**#074 완료 요약(`.cowork` 다이어트):** project_state 119KB→22KB / my_state 89KB→5KB / task_registry MS-005 거대셀 요약 / `state_archive.md`(Log) 신설로 과거 서사 바이트 이관(사실 손실 0) / Context Loading Guide에 역방향 인덱스+archive 등록 / ADR-013 "(최종)" 구 트리→ADR-016 포인터(Rule 1). ADR-004/006/015는 #061/#062에서 이미 정리됨(무변경).

**후속 이월(저심각):** TASK-134 고급 traffic(priority/예약/head-on 데드락), TASK-104 실드라이버(FINETECH/In2Power)·Releasing 타임아웃·opportunity charging, e2e 테스트 헬퍼 `tests/support.rs` 추출(2번째 통합 테스트 생길 때).

- ✅ **완료(#073): TASK-051 Fleet Server E2E** — `servers/fleet/tests/e2e.rs` 신규(통합 테스트, 추가 의존성 0). **async(FleetRuntime+SimAdapter, 실 물리) 5종**: 미션 완주+ZoneEntryGranted / 충전 사이클(20%→≥90%·ChargingStarted+Completed·charger Available 복귀) / 미션+충전 동시 / zone 경합 2/2 완주(데드락 없음) / 미션 취소→Cancelled. **sync(FleetServer+ScriptedPort, 결정 드라이버) 5종**: 미션 라이프사이클 / 취소→CancelTask interrupt+Cancelled / 저SoC reserve+nav-to-dock dispatch / healthy 미충전 / zone 경합 r2 Pause+ZoneEntryGranted. **설계 사실**: sync tick은 advance 미호출+세션 mut 미노출 → sim 물리 미구동(실 어댑터 I/O-driven·advance no-op), 상태 주입 방식이 sync E2E 정석. **Sage 리뷰(/code-review high, 4 finder)**: CONFIRMED 2 수정(불필요 `#[allow(dead_code)]` 제거·sync 경합 단언 r1=0/r2=1 강화), REFUTED(충전 타이밍 오산·cancel 동기 전이·spec 실사용·헬퍼 doc-comment 비대상), 이월(실시간 sleep=기존 runtime.rs 관례·헬퍼 중복). 62 tests(52 lib + 10 e2e), clippy 0, fmt clean. **→ MS-005 MVP 종결.**

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #073 (2026-06-30, TASK-051 Done → MS-005 종결)**: `servers/fleet/tests/e2e.rs` E2E 10종(async 5 + sync 5) 양 런타임 검증(충전 사이클·미션·zone 경합·취소). Sage 리뷰(/code-review high) Pass — CONFIRMED 2 수정. 62 tests, clippy 0, fmt clean. → **MS-005 MVP 9/9 종결.**
- **세션 #072 (2026-06-30, TASK-104 Part D Done)**: FleetCore 전용 에너지 정책 — charger 레지스트리 + ChargeAssignment 상태머신(reserve→dock→charge→SoC목표→release→복귀) + sim charge 거동 + 커널 ChargingStarted/Completed. Essence Human 승인. → TASK-104 종결(8/9).
- **세션 #071 (2026-06-29, 빌드 안정화 + TASK-049/050/104 A~C)**: SAC off 확정 + 클린 풀빌드 그린. TASK-049(Fleet 코어+async 런타임+WS/gRPC) Done, TASK-050(Redis Stream) Done, TASK-104 Part A/B/C(RSK-010·012 Closed).
- **그 이전(#033~#068) 핸드오프·재개지점 상세는 [state_archive.md](state_archive.md).**

---

## Human 확인 필요 사항
> 열린 항목만 유지하고, 해결된 이력은 세션 로그나 관련 기준 문서에 남긴다.

| ID | 항목 | 우선순위 | 관련 문서 | 상태 |
|----|------|---------|----------|------|
| HC-2026-04-24-001 | **SafetyZonePort 리네임 논의** — `ProtectiveStopPort` 로 확정 (2026-04-25 #054). IEC 61800-5-2 SS1/SS2 + ISO 13849 Protective Stop 매핑. ADR-012 Amendment 2026-04-25 + 12 파일 doc/doc-comment 치환 완료 | Medium | ADR-012 Amendment 2026-04-25, 세션 로그 #054 | **Resolved (2026-04-25 #054)** |

- `우선순위`: `High` / `Medium` / `Low`
- `상태`: `Open` / `Resolved` / `Deferred`

---

## 주요 리스크 / 주의사항
> 현재 영향이 있는 리스크 위주로 유지하고, 닫힌 리스크의 상세 이력은 별도 기준 문서에 남긴다.

| ID | 내용 | 대응 상태 | 비고 |
|----|------|-----------|------|
| RSK-010 | 충전 세션 중 contactor Closed → 항상 Emergency alarm 표면화, 관제 UI 오탐 가능 | Open | `risk_register.md` / TASK-103 RV-103-02 / TASK-104 spec input |
| RSK-011 | Fleet-facing 로봇 health snapshot 의 multi-mutex race 가능성 | Open | `risk_register.md` / TASK-103 RV-103-05 / MS-005 설계 input |
| RSK-012 | `MotionEnvelope` 회생 제동 CCL 제약 미표현 — 단일 `max_accel` 필드로 traction vs regen 분리 불가 | Open | `risk_register.md` / TASK-089B 후속 트리거 3 / TASK-104 spec input / ADR-005 후속 Amendment 후보 |
| ~~RSK-009~~ | ~~Thermal safety grade 가 BMS flag 에만 의존~~ | **Closed (2026-04-23 #048)** | ADR-005 Amendment #3 + TASK-125 Done |

- `대응 상태`: `Open` / `Mitigating` / `Closed`

---

## 최근 승인된 결정

> ADR 전체 목록·상태·번복(hard-reset/supersede) 이력은 **[adr_registry.md](../03_design_artifacts/adr_registry.md)** 단일 소스에서 관리한다. 현재 등록: **ADR-001~019** (ADR-013 = Superseded by ADR-016). 이 표는 stale 중복이라 제거(#074) — 상세는 registry → `adrs/ADR-*.md`.

---

## 최근 변경 파일 / 산출물
> 최근 핵심 변경만 짧게 남기고, 장기 이력은 세션 로그에 누적한다.

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| — | 최근 변경 파일 / 산출물 상세 이력(TASK-020 ~ TASK-123D)은 세션 로그 및 [state_archive.md](state_archive.md)로 이관 (MS-005/003/010/004 누적) | 이관됨(#074) |

---

## 활성 산출물
> 활성 상태인 항목만 유지하고, 상세 내용은 목록 문서에서 우선 찾은 뒤 필요 시 상세 문서를 본다.

| 유형 | ID | 제목 | 상태 | 비고 |
|------|----|------|------|------|
| Intent | INT-001 | Solution Management (기준정보, 솔루션 라이프사이클, OTA 관리) | Approved | 승인 완료 |
| Intent | INT-002 | Probe Core Framework (World Model IR, Event Log, Clock, Determinism) | Approved | 승인 완료 |
| Intent | INT-003 | Robot Control & Simulation (Adapter Trait, Capability, Sim/Real) | Approved | 승인 완료 |
| Intent | INT-004 | Fleet Management (Orchestrator, Traffic, Task Allocation) | Approved | 승인 완료 |
| Intent | INT-005 | Solution Client (WebAssembly + Web) | Approved | 승인 완료 |
| Intent | INT-006 | SW Agent & OTA Deployment | Approved | 승인 완료 |
| Intent | INT-007 | Host Simulation (상위 시스템 시뮬레이터) | Approved | 승인 완료 |
| Milestone | MS-001 | Core Framework | Done | TASK-001~008, 120 tests |
| Milestone | MS-002 | Robot Adapter Layer | Done | TASK-009~013, 272 tests |
| Milestone | MS-003 | Solution Server MVP | Planned | MS-001 의존 |
| Milestone | MS-004 | Robot Control Enrichment | In Progress | 6 Phase, Phase 5 진행 중 (TASK-101/102 Done), TASK-020~041 + 099~103 |
| Milestone | MS-005 | Fleet Server MVP | Planned | MS-001, MS-004 의존, TASK-044~051 + 104 |
| Milestone | MS-006 | Simulation & Replay | Planned | MS-002, MS-004 의존, TASK-052~056 |
| Milestone | MS-007 | Solution Client | Planned | MS-003, MS-005 의존, TASK-057~063 + 105~106 |
| Milestone | MS-008 | Agent, OTA & Host Sim | Planned | MS-003 의존, TASK-064~067 |
| Milestone | MS-009 | Advanced Kinematics & Locomotion | Planned | MS-004 의존, TASK-068~080 (QuadSteer/MobED, Quadruped, Humanoid) |
| Milestone | MS-010 | Device & Attachment Framework | Planned | MS-004 의존, TASK-081~089 + 107~110 (2-Layer 재구조화) |
| Milestone | MS-011 | External Integration Framework | Planned | MS-005 의존, TASK-090~098 + 111~112 |
| Milestone | MS-012 | Advanced Localization Algorithms | Planned | MS-004 의존, TASK-042~043 + 113~116 (INT-008) |
| Milestone | MS-013 | Sensor Simulation & Tier 3 | Planned | MS-012 의존, TASK-117~121 (INT-008) |

- `Intent`: `Draft` / `Approved` / `Superseded` / `Split` / `Closed`
- `Milestone`: `Planned` / `In Progress` / `Review` / `Done`
- `User Story`: `Draft` / `Approved` / `Implemented`
- `Task`: `Planned` / `In Progress` / `Review` / `Done`

---

## 컨텍스트 로딩 가이드 (Context Loading Guide)

### 핵심 규칙

- 항상 로드: 이 문서(`project_state.md`), `02_project_definition/deliverable_plan.md`, `members/<이름>/workspace/my_state.md` (1인 프로젝트도 동일 경로), 최신 세션 로그
- 팀 프로젝트에서는 `members/team_board.md`도 함께 로드한다.
- 현재 Phase 관련 목록 문서를 먼저 읽고, 필요한 기준 본문과 상세 문서를 추가한다.
- `templates/`, `imported_context/`, `06_evolution/state_archive.md`, 오래된 세션 로그는 기본적으로 로드하지 않는다.
- **`06_evolution/state_archive.md`** = 과거 세션 서사·이력 아카이브(Log 역할). project_state 의 요약이 포인터로 가리키며, 특정 과거 세션(#0NN) 맥락이 필요할 때만 해당 섹션을 연다. 매 세션 로드 대상 아님.
- `cowork.md`, `session_protocol.md` 등 규칙 문서는 첫 세션 숙지 후 필요할 때만 관련 섹션을 참조한다.
- imported context는 필요한 사실을 추출해 기준 문서에 반영한 뒤 보조 근거로만 활용한다.

### 권장 로딩 순서

1. `project_state.md` -> `deliverable_plan.md`
2. `members/<이름>/workspace/my_state.md` + 최신 세션 로그
3. 현재 Phase 관련 목록 문서 / 기준 본문
4. 필요한 상세 문서 (`INT-*`, `MS-*`, `TASK-*`, `ADR-*`)

### 역방향 인덱스 (필요한 데이터 → 어디를 보나)

> project_state 는 "현재 + 포인터"만 유지한다. 상세가 필요하면 아래 표대로 한 단계씩 따라간다.

| 필요한 것 | 먼저 | 상세 |
|-----------|------|------|
| 과거 세션 맥락 / 완료 서사 | `06_evolution/state_archive.md` | 해당 `members/*/workspace/session_logs/session_*.md` |
| ADR 결정·상태·번복 이력 | `03_design_artifacts/adr_registry.md` | `adrs/ADR-*.md` (본문 = 현 결정만, Rule 1; 이력은 registry 비고 + commit + 세션 로그) |
| Task 상세·수락기준 | `04_implementation/task_registry.md` | `tasks/TASK-*.md` (있으면) — 없으면 registry 비고 + 세션 로그 |
| Milestone 범위·진척 | `04_implementation/milestone_registry.md` | `milestones/MS-*.md` |
| 리스크 상세 | project_state `주요 리스크` | `02_project_definition/risk_register.md` |
| 재사용 인사이트/패턴 | `06_evolution/knowledge_base.md` | 관련 세션 로그 |

- 개별 `tasks/TASK-*.md` 는 전 Task 에 존재하지 않는다(예: TASK-051/104 없음). 없으면 `task_registry.md` 비고 + 세션 로그가 SSOT.

### 단계별 로딩 맵 (Phase Map)

| Phase | 즉시 로드 | 필요 시 참조 |
|-------|----------|-------------|
| **Define** | `02_project_definition/intent_registry.md`, `02_project_definition/user_story_registry.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `02_project_definition/risk_register.md`, `02_project_definition/deliverable_plan.md` | `02_project_definition/intents/INT-*.md`, `02_project_definition/user_stories/US-*.md`, `02_project_definition/domain_glossary.md` |
| **Design** | `03_design_artifacts/adr_registry.md`, `03_design_artifacts/domain_model.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md`, `03_design_artifacts/tech_stack.md` | `03_design_artifacts/adrs/ADR-*.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `03_design_artifacts/ui_spec.md` |
| **Build** | `04_implementation/milestone_registry.md`, `04_implementation/task_registry.md`, `04_implementation/coding_convention.md`, `04_implementation/review_checklist.md` | `04_implementation/milestones/MS-*.md`, `04_implementation/tasks/TASK-*.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md` |
| **Verify** | `05_verification/test_strategy.md`, `05_verification/test_case.md`, `05_verification/verification_evidence.md`, `04_implementation/task_registry.md`, `05_verification/quality_gate.md` | `04_implementation/tasks/TASK-*.md`, `02_project_definition/requirement_spec.md`, `03_design_artifacts/*` |
| **Evolve** | `06_evolution/*` | 필요에 따라 전체 프로젝트 문서 |
| **Deliver** | `07_delivery/*`, `05_verification/quality_gate.md`, `05_verification/verification_evidence.md` | `02_project_definition/deliverable_plan.md`, 전체 프로젝트 문서 |

---

## 작성 / 유지 규칙

- 이 문서는 세션 로그를 대체하지 않는 공유 재개 인덱스다.
- 표와 요약 섹션에는 현재 실제 값만 적고, 값이 없으면 `없음`으로 적는다.
- `INT-*`, `MS-*`, `TASK-*` 표기는 형식 안내일 뿐이며, 실제 값이 생기면 바로 교체한다.
- `한 줄 상태`, `현재 작업 스트림`, `다음 시작점`, `AI 핸드오프 메모`는 보통 3~5줄 이내로 유지한다.
- 같은 사실을 여러 섹션에 반복하지 말고, 요약 1회 + 관련 ID/문서 경로로 연결한다.
- 세션 로그의 raw 메모, 미확정 가설, 1회성 디버깅 흔적은 그대로 복사하지 않는다.
- 어떤 섹션이 길어지면 먼저 요약으로 압축하고, 자세한 맥락은 목록 문서 / 상세 문서 / session log / 다른 기준 본문에서 참조하게 한다.
- `최근 변경 파일 / 산출물`, `Human 확인 필요 사항`, `주요 리스크`는 항목이 없더라도 `없음` 상태를 명시한다.
