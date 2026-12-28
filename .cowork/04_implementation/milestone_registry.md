# Milestone Registry

> 마일스톤 인덱스 — Intent와 Task 사이의 중간 완료 지점을 관리한다

---

## 목적

Milestone은 `Phase`와 다르다.
`Phase`가 프레임워크의 고정 라이프사이클이라면, Milestone은 프로젝트별 중간 완료 단위다.

- 어떤 묶음이 "의미 있게 끝났다"고 볼 수 있는지 정의한다
- Task를 묶는 중간 계층으로 사용한다
- 작은 프로젝트에서는 상세 파일 없이 이 문서만으로 경량 운영할 수 있다

---

## 기록 규칙

- registry에는 `MS-000` 같은 더미 ID를 남기지 않는다.
- 항목이 없을 때는 표에 예시 행을 넣지 않고 `현재 등록 Milestone 없음`만 남긴다.
- `문서 경로`는 상세 Milestone 문서를 만든 경우에만 채우고, 경량 운영이면 비워둘 수 있다.
- `관련 Task`에는 현재 진행을 대표하는 `TASK-*`만 짧게 적고, 연결된 Task가 없으면 `없음`으로 적거나 비운다.

---

## Milestone 목록

> **Task 소속과 수의 정본은 원장이다**(#438) — `task_registry.md` 의 「관련 Milestone」 칸 · 마일스톤별 수 = `python .cowork/tools/hygiene_check.py --milestones`. 아래 「관련 Task」 칸은 계획 시점의 묶음이라 뒤에 더해진 Task 가 빠져 있을 수 있다. 상태 칸에 Task 수를 손으로 적지 않는다.

| Milestone ID | 제목 | 관련 Intent | 주 Phase | 상태 | 관련 Task | 의존 | 문서 경로 | 비고 |
|--------------|------|-------------|----------|------|-----------|------|----------|------|
| MS-001 | Core Framework | INT-002 | Build | Done | TASK-001~008 | 없음 | `milestones/MS-001_Core_Framework.md` | probe-world, probe-event, probe-clock, 120 tests |
| MS-002 | Robot Adapter Layer | INT-003 | Build | Done | TASK-009~013 | MS-001 | `milestones/MS-002_Robot_Adapter_Layer.md` | probe-fleet-interface, probe-robot, probe-fleet-interface-{stub,vda5050}, 272 tests (구 probe-adapter* — ADR-016/017 #061 rename). 📌 **범위 주기(#091)**: vda5050 크레이트는 타입+매핑 초안 — MQTT I/O 미포함. 본 Done = 계약·stub·매핑 범위이며 실기능 어댑터 = TASK-142 |
| MS-003 | Solution Server MVP | INT-001 | Build | **Done (#068)** | TASK-014~019 + 136 | MS-001 | `milestones/MS-003_Solution_Server_MVP.md` | servers/solution, PG 스키마, REST CRUD, 솔루션 라이프사이클, OTA, World Pack. **#067: Phase 0 데이터티어(`deploy/`) + TASK-014 스키마 + 015 기준정보 6종 CRUD + 016 라이프사이클·Promotion Gate. #068: 017 OTA(multipart+Ed25519 BR-SOL-04+SHA-256+deploy) + 018 World Pack(probe-world IR+compute_hash 재현, 불변 BR-SOL-07) + 019 E2E. 6/6 종결.** 단위 7 + 통합 14. SimulatorControlPort driver(ADR-017 평면②)는 TASK-129(MS-006)로 위임. TASK-128 core 완료로 unblock (#061) |
| MS-004 | Robot Control Enrichment | INT-003, INT-004 | Build | **MVP Done (#438 · Master 「권고대로」) · 후속 Planned 3** — TASK-040 · 041(고급 경로 계획) · 099 | TASK-020~041 + 099~103 + 123(§A~H) + 124~125 + 127(§A~B) + 140 + 148 | MS-002 | `milestones/MS-004_Robot_Control_Enrichment.md` | 6 Phase (Phase 7 제거→MS-012 이관), 확장번호 정규화 |
| MS-005 | Fleet Server MVP | INT-004 | Build | **MVP Done (9/9, #073) · 후속 In Progress(#288 정정)** | **MVP** TASK-044~051 + 104 · **post-MVP** 134~135 + 143~146 + **161** + 215 · 216(#291) | MS-001, MS-004 | `milestones/MS-005_Fleet_Server_MVP.md` | probe-orchestrator, plugins/strategies/orchestration, servers/fleet, Fleet sim-agnostic. **TASK-128 core 완료로 unblock (#061, ADR-016)**. **종결(#073): TASK-051 Fleet Server E2E Done(Sage Review Pass) — `servers/fleet/tests/e2e.rs` 10종(sync 5 + async 5): 충전 사이클·미션 완주·미션+충전 동시·zone 경합·미션 취소를 양 런타임(FleetServer/FleetRuntime)으로 검증. 62 tests(52 lib + 10 e2e), clippy 0, fmt clean.** |
| MS-006 | **현장 시뮬레이션 — 파일럿 대체** (Simulation & Replay) | INT-002, INT-003 | Build | **In Progress** · 핵심(#290 재정의 · ADR-093) — #438 정정: Task 여섯이 진행 중인데 Planned 로 남아 있었다 | **핵심** TASK-210 · 211 · 212 · 213 · **뒤** TASK-052 · 053(범위 재기술) · 054 · 055 · 129 · 142 · 163 · 164 · 끝 130 · 139 · 취소 056(→ B6) | MS-002, MS-004 | `milestones/MS-006_Simulation_Replay.md` | 목표 = ADR-093 합격 기준 일곱(A 물동량 · B 고장 주입 · C 장애 · D 72 h · E 운영자 · F 운영 중 업데이트 · G 상위 오동작) 통과 · 공통 판정 주문 유실 0. servers/simulation(TASK-210) · 시나리오 실행기(TASK-211) · Replay. 순서 = TASK-209 → TASK-210 S0 – S1 → 그 뒤 #288 순서(TASK-203 · 202 · 201)와 함께 Master |
| MS-007 | Solution Client | INT-005 | Build | **In Progress (#076)** | TASK-057~063 + 058(§A~E) + 105~106 + 122 + 137~138 + 141 + 147 + 151 + 153~155 + 157 + **160 + 162 + 165 + 189** + 214(#291) + 247(#439) | MS-003, MS-005 | `milestones/MS-007_Solution_Client.md` | React + WebGL + WASM, 6뷰 + 편집기 (ADR-006 키오스크/라이브 뷰 추가). **#076 Slice 0 + Foundation Sprint(P1~P4) 완료. #078 TASK-058 §A–E 분해, #080 ADR-020→TASK-141 신설, #081 디자인 이터레이션 게이트.** |
| MS-008 | Agent, OTA & Host Sim | INT-006, INT-007 | Build | **In Progress (#141 정정)** | TASK-064~067 + 149~150 + 158 + **159** | MS-003 | `milestones/MS-008_Agent_OTA_OrderSim.md` (파일명 유지, 내용은 Host Sim으로 갱신됨) | servers/agent, servers/host-sim. **⚠ 상태 정정(#141)**: TASK-066 In Progress · TASK-158 Done(#135)인데 `Planned` 로 남아 있었다. **#141 = ADR-046 이 이 MS 를 그림의 허리로 지정** — 소프트웨어 3층(`SwPackage`→`SwRelease`→`SwInstance`) · **인스턴스 = 원격 운영 지점** · 조직은 인스턴스가 직접 든다 · **`probe-agent` 인스턴스만 사람이 손으로 심는다**(그 뒤 원격 설치의 트리거는 미결 — TASK-065). **TASK-064 가 브로드캐스트 발견을 든다**(기계 목록의 주인 — 신설 대상 아님, 이월 B28ⓓ 흡수). 보내는 쪽(TASK-017 OTA API)은 **Done(#068)**, 받는 쪽만 공백 |
| MS-009 | Advanced Kinematics & Locomotion | INT-003 | Build | Planned | TASK-068~080 | MS-004 | `milestones/MS-009_Advanced_Kinematics_Locomotion.md` | FourWheelSteer(MobED/Swerve), Legged(Humanoid/Quadruped), PostureControl |
| MS-010 | Device & Attachment Framework | INT-003 | Build | **MVP Done (#065) · 후속 In Progress** — TASK-206 · 207(TASK-209 는 Done #352) | TASK-081~089 + 089 §B + 103 §S + 107~110 + 127(§C~D) + 131~133 | MS-004 | `milestones/MS-010_Device_Attachment_Framework.md` | 2-Layer Device, ports/probe-device 단일 크레이트(R4) + plugins/devices/, 설정 조립, 예지보전(089), Safety Brake(103S), 통합테스트(110) 전부 Done. ports/probe-recording + plugins/adapters/{recording,maintenance} 신설 |
| MS-011 | External Integration Framework | INT-001~007 | Build | Planned · **TASK-152 Done(#291)** — ⑤ = 이월 B1 · 생성자 감사 = B2 | TASK-090~098 + 111~112 + 128 + 152 | MS-005 | `milestones/MS-011_External_Integration_Framework.md` | 통신/서비스 Port(ports/), plugins/adapters/, 시설, 알고리즘 SDK, 영상 (ADR-016/006). **TASK-128 core 완료로 unblock (#061)** |
| MS-012 | Advanced Localization Algorithms | INT-008 | Build | Planned | TASK-042~043 + 113~116 + 156 | MS-004 | `milestones/MS-012_Advanced_Localization.md` | FAST-LIO2, Voxel-SLAM, Relocalization (MS-004에서 이관) + **로봇↔CAD 프레임 정합(TASK-156, ADR-027, #106)** |
| MS-014 | 운영 준비 (관측성 · 백업/복구 · 설정 통합) | INT-001~007 | Verify | **Planned (#218)** — 트리거 = **#290 축별 재걸기**(관측성 = TASK-211 S5 전 · 되돌리기 = TASK-211 S6 · 설치 절차 · 설정 = 첫 출시 준비 · ADR-093) | 트리거 뒤 실사로 분해 | — | `milestones/MS-014_Operational_Readiness.md` | PROP-004 Approved(#218) · B31 흡수 · 원장 복제 = TASK-193 R11 · Fleet 헬스 = TASK-193 R2 |
| MS-015 | 교통 정책 (노드 · 링크 자원 · 창 갱신 · 교차로 · 주행 그림자 · 양보 · 링크 회피) | INT-004 | Build | **In Progress (#367)** — Master 「스케줄은 권고대로」 | TASK-134 · TASK-135 · TASK-236 · TASK-237 · TASK-239 · TASK-241 | MS-005 | `milestones/MS-015_Traffic_Policy.md` | ADR-103 · RSK-013 · B15 흡수 · 50 대 주행 교착 넷 |
| MS-016 | 관제 계획 고도화 (시간 기반 경로 비용 · 예상 완료 시간 배정 · 실측 보정) | INT-004 | Build | **In Progress (#434)** — Master 「고급 관제 정책 · 스케줄 정리」(#371) · #434 ADR-109 Accepted · 시기 AI 위임 | TASK-238 · 연결 TASK-215 · B112 | MS-015 · TASK-237 | `milestones/MS-016_Fleet_Planning.md` | 교통 = 「어떻게 안 막히게」 · 이 MS = 「누구를 어느 길로」 |
| MS-013 | Sensor Simulation & Tier 3 | INT-008 | Build | Planned | TASK-117~121 | MS-012 | `milestones/MS-013_Sensor_Simulation_Tier3.md` | SensorSimPlugin, 레이캐스팅, Neural Sensor Model |

- `주 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Planned` / `In Progress` / `Review` / `Done` / `Deferred`

---

## 운영 규칙

- AI가 초안을 제안하고 Human이 승인하여 확정한다.
- 상세 계획이 필요한 경우 `milestones/MS-*.md`를 생성한다.
- 짧은 프로젝트에서는 이 문서의 행 단위로만 관리할 수 있다.
