# My State — lim8603

> 개인 작업 상태 인덱스 — 내 세션의 AI가 가장 먼저 읽는 개인 문서

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 이름 | lim8603 |
| 역할 (Role ID) | Master (프로젝트 오너) |
| 활성 Milestone | MS-004 (In Progress) / MS-003 (Planned) / MS-005 (Planned) / MS-009~011 (Planned) |
| 마지막 갱신일 | 2026-04-18 (#035) |
| 참조 세션 로그 | session_2026-04-18_007.md (#035) |

---

## 현재 담당 작업

| Task ID | 제목 | 관련 Milestone | 상태 | 진행률 | 블로커 |
|---------|------|----------------|------|--------|--------|
| TASK-103 | BMS/Contactor → Safety Degrade + Charge/Health Demand Signal | MS-004 | In Progress | 8/10 steps | 없음 |

---

## 오늘의 세션 Intent

| 세션 | 날짜 | 세션 Intent | 대상 Milestone | 대상 Task | 결과 |
|------|------|------------|----------------|-----------|------|
| #001 | 2026-03-30 | Probe 프로젝트 착수, DEFINE 단계 진입 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #002 | 2026-03-30 | INT-003~007 상세 등록, 전체 Approved, 도메인 이관, deliverable_plan, 팀 구성 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #003 | 2026-03-31 | ADR 2건, requirement_spec, functional_spec, tech_stack 확정 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #004 | 2026-03-31 | Gate 2 점검, risk_register 8건, user_story 9건, Design Phase 진입 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #005 | 2026-04-01 | Git 브랜치 전략, domain_model v1.1 작성·리뷰, 용어 일괄 반영 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #006 | 2026-04-02 | interface_contract.md v1.0 작성 (gRPC/MQTT/REST/WebSocket/WASM 계약) | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #007 | 2026-04-03 | ADR-003 + data_model v1.0 + ui_spec v1.0 + front-end-design 분석 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #008 | 2026-04-04 | ui_spec 리뷰, Storybook 세팅, Gate 3 통과, Build Phase 전환 | 프로젝트 공통 | 프로젝트 공통 | 완료 |
| #009 | 2026-04-04 | TASK-001~005 (workspace, proto, world, event, clock) | MS-001 | TASK-001~005 | 완료 |
| #010 | 2026-04-04 | TASK-006~008 (WASM, 단위 테스트, 통합 테스트) — MS-001 완료 | MS-001 | TASK-006~008 | 완료 |
| #011 | 2026-04-04 | TASK-009~013 (adapter, sim, robot, vda5050, 통합 테스트) — MS-002 완료 | MS-002 | TASK-009~013 | 완료 |
| #013 | 2026-04-05 | TASK-020~025 (FK/IK 4타입, probe-math, DriveProfile) — MS-004 Phase 1+2 | MS-004 | TASK-020~025 | 완료 |
| #014 | 2026-04-05 | TASK-026 비대칭 가감속 + 도착 감속 | MS-004 | TASK-026 | 완료 |
| #015 | 2026-04-06 | TASK-028 프로세스 아키텍처 | MS-004 | TASK-028 | 완료 |
| #016 | 2026-04-06 | ADR-006 커버리지 검사 + GAP 10건 해소 | MS-004~011 | 문서 보강 | 완료 |
| #017 | 2026-04-07 | TASK-030/030A/031 + ADR-007/008/009 + docs/algorithms/ | MS-004 | TASK-030~031 | 완료 |
| #018 | 2026-04-08 | TASK-032 리서치 + DWA→MPPI 전환 + ADR-010 | MS-004 | TASK-032 | 완료 |
| #019 | 2026-04-08 | TASK-034 센서 인터페이스 trait + probe-device 신설 | MS-004 | TASK-034 | 완료 |
| #020 | 2026-04-09 | TASK-035/036/038 반사판 로컬라이제이션 + 퓨전 + TransformTree | MS-004 | TASK-035/036/038 | 완료 |
| #021 | 2026-04-10 | ADR-013 Plugin Architecture & Directory Layout (Phase 1) | MS-004 | ADR-013 | 완료 |
| #023 | 2026-04-13 | ADR-015 Fleet Server Internal Architecture 확정 (Dual-Loop, Robot Session Actor, Host/Client) |
| #022 | 2026-04-12 | ADR 회고 + 명칭/구조 정합성 개선 (HMI, builtins, HostInterface, HostSim) | 공통 | 공통 | 완료 |
| #023 | 2026-04-13 | ADR-015 Fleet Server Internal Architecture 확정 | MS-005 | ADR-015 | 완료 |
| #025 | 2026-04-15 | 도메인 3크레이트 코드 리뷰 + core 리네이밍 | MS-004 | 리뷰/리팩토링 | 완료 |
| #026 | 2026-04-16 | 루트 구조 개선 — plugins/ 도입 + 경고 정리, navigation 코드 리뷰 31건 | 공통, MS-004 | 리팩토링/리뷰 | 완료 |
| #026 | 2026-04-16 | 루트 구조 개선 — plugins/ 도입 + 경고 정리 | 공통 | ADR-013 amend | 완료 |
| #027 | 2026-04-16 | navigation 크레이트 리네이밍 + 코드 리뷰 31건 수정 | MS-004 | 리뷰/리팩토링 | 완료 |
| #028 | 2026-04-16 | fleet-planners→routers 리네이밍 + localization/perception 코드 리뷰 39건 | 공통, MS-004 | 리뷰/리팩토링 | 완료 |
| #029 | 2026-04-18 | 5 core 크레이트 코드 리뷰 32건 + kinematics 부호 버그 1건 = 33건 / 847 tests | 공통, MS-004 | 리뷰/리팩토링 | 완료 |
| #030 | 2026-04-18 | clippy 잔여 4건 cleanup + TASK-101 (BmsPort) 완성 + ADR-013 Amendment 2026-04-18 | MS-004 | clippy + TASK-101 | 완료 |
| #031 | 2026-04-18 | TASK-102 (ContactorPort) 완성 — 본질 결정 5건 + Phase A~F 체계 + Fault trap + is_conducting/is_controllably_closed 분리, 988 tests | MS-004 | TASK-102 | 완료 |
| #032 | 2026-04-18 | TASK-103 본질 결정 Q1~Q9 승인 + Step 1~5/10 구현 (BmsTelemetry DCL/CCL + snapshot/health/envelope/mapping + PowerEnvelope + ChargeProgressMonitor, +94 tests → 1082) | MS-004 | TASK-103 | 중단 (Step 6~10 이월) |
| #033 | 2026-04-18 | TASK-103 Step 6 완료 — SafetyMonitor 리팩터 (`check(&BatteryStatus, &ContactorBankStatus, estop_active)`) + SocBand hysteresis + worst-wins 집계 + runtime/safety_thread 연동 + power_envelope clippy 4건 cleanup, +16 tests → 1098 | MS-004 | TASK-103 | 진행 중 (Step 7~10 이월) |
| #034 | 2026-04-18 | TASK-103 Step 7 완료 — Step 6 이월 리스크 1/3/5 해결 + SafetyInputs `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` snapshot + SharedHealthState 신설 (envelope + demand) + HealthDemand::from_signals 3축 매핑 + safety_thread 에 SafetyMonitor + PowerEnvelope + ChargeProgressMonitor 3 monitor 통합 + BatteryStatus doc 멀티팩 확장 여지 명시, +37 tests → 1135 | MS-004 | TASK-103 | 진행 중 (Step 8~10 이월) |
| #035 | 2026-04-18 | TASK-103 Step 8 완료 — VelocityShaper dynamic cap 결선: `shape_with_envelope(target, envelope, dt)` + `shape()` UNRESTRICTED delegate, `RobotRuntime::tick_with_envelope` + `tick()` delegate, `control_thread::spawn` 에 `SharedHealthState` 파라미터 + 매 tick `envelope()` → `tick_with_envelope`, `RobotProcess` 가 `health_state.clone()` 연결, envelope_flows_into_control_loop smoke test. 추가 발견: 브레이크 power-logic (off/on) 미모델링 → MS-010 `TASK-089B` 후보, +23 tests → 1158 | MS-004 | TASK-103 | 진행 중 (Step 9~10 이월) |

---

## 다음 시작점

1. **TASK-103 재개 — Step 9** (최우선): probe-tests 통합 시나리오 4건 — (1) battery drain → speed+envelope 동시 축소, (2) charge 시작 → stagnation → Warning + `ServiceDemand::ChargerNotProgressing` (stagnation window 테스트용 축소 주입 선행 필요), (3) charge contactor 닫힘 → motion=0, (4) ThermalRunaway → Critical + `ThermalDemand::Evacuate`
2. TASK-103 Step 10: 문서 동기화 + TASK-101 amendment 표기 + Phase E 계획/실제 불일치 정리 (safety.rs 폴더 전환 미이행 반영)
3. MS-004 Phase 5: **TASK-100** (probe-system OS 모니터링) — 독립, TASK-103 완료 후
4. MS-003 병렬: **TASK-014** (PostgreSQL 스키마 마이그레이션)
5. MS-010 신규 TASK 후보: **TASK-089B — BrakePort + power-logic 옵션** (off/on 브레이크 전원 유형 모델링, 세션 #035 발굴)

---

## 최근 결정/작업 메모

- **세션 #035**: **TASK-103 Step 8 완료** — VelocityShaper dynamic cap 결선. (1) `shape_with_envelope` 신규 + `shape` UNRESTRICTED delegate, accel cap = profile × envelope min, decel 은 profile 유지 (브레이크 무게 — 회생 제동 CCL 제약은 TASK-104 후속), velocity_factor 가 target scale + max-speed clamp 이중 적용, stale accel 매 tick clamp, dead-zone `min` 을 effective `max` 로 clip (clamp_speed debug_assert 회피), `sanitize_accel_cap` / `sanitize_velocity_factor` 헬퍼, jerk 무관. (2) `RobotRuntime::tick_with_envelope` 신규 + `tick` delegate, Emergency short-circuit 은 envelope 독립. (3) `control_thread::spawn` 에 `SharedHealthState` 파라미터 + 매 tick envelope 샘플, `RobotProcess` 가 health_state 연결, `envelope_flows_into_control_loop` smoke test (FULL_STOP → velocity=0). (4) Human 발굴 — 브레이크 전원 유형 (off/on) 미모델링 → MS-010 `TASK-089B` 후보. **1158 tests (+23), 0 failed, workspace clippy 0 errors**
- **세션 #034**: **TASK-103 Step 7 완료** — SafetyInputs atomic snapshot + SharedHealthState + 3 monitor 통합. (1) Step 6 이월 리스크 선행 처리: `BatteryStateBlocksMotion` 룰을 `PreCharging|Balancing|Fault` 로 축소 (`Charging` 제외, 회생 제동 허용), `set_battery_thresholds` 에 band-width validation, `check()` 부작용 doc 보강. (2) `SafetyInputs` 에 `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` 추가 (arc-swap 보류, std Mutex 선택 — 100Hz × μs critical section 에서 contention 미미). (3) `SharedHealthState` 신설 (envelope + demand Mutex, Clone). (4) `HealthDemand::from_signals()` + `SocThresholds` + sub-enum 빌더. (5) safety_thread 에서 3 monitor 구동, worst-wins alarm (safety ⊕ progress), demand 조립. (6) `BatteryStatus` doc 에 멀티팩/hot-swap 확장 여지 메모 (MS-009/MS-010 후속 TASK). **1135 tests (+37), 0 failed, clippy 0 errors**
- **세션 #033**: **TASK-103 Step 6 완료** — SafetyMonitor 리팩터. `check(&BatteryStatus, &ContactorBankStatus, estop_active) -> Option<AlarmGrade>` 시그니처 교체, 내부 `SocBand` 상태 + 3pp hysteresis (Caution 20↔23%, Warning 15↔18%), worst-wins 집계 (`critical_fault` + contactor weld + BMS/Contactor flag + interlocks + E-Stop), `BAND_HYSTERESIS_DELTA` 상수로 custom thresholds 호환, `set_battery_thresholds` 시 band latch 리셋. runtime/safety_thread 호출처 갱신 (`ContactorBankStatus::UNKNOWN` 기본 + scalar-from-f64 헬퍼 — Step 7 에서 실 snapshot 연결). power_envelope `manual_range_contains` clippy 4건 cleanup. **1098 tests (1082 → +16), 0 failed, workspace clippy 0 errors**
- **세션 #032 (중단)**: **TASK-103 본질 결정 Q1~Q9 승인 + Step 5/10 까지 구현**. Step 6 (SafetyMonitor 리팩터) 이전에 의도적 중단 — 컨텍스트 여유 확보 후 재개. 전체 essence 는 `tasks/TASK-103.md` 에 보존. **1082 tests (988 → +94), 0 failed**. 제목 변경 확정: "BMS/Contactor → Safety Degrade + Charge/Health Demand Signal" (실제 충전 복귀 오케스트레이션은 TASK-104 Fleet 로 범위 분리 명확화)
- **세션 #032 신규 모듈 (probe-robot)**: `snapshot`(BatteryStatus+ContactorBankStatus)/`health`(HealthDemand+3 demand enums)/`envelope`(MotionEnvelope)/`mapping`(flag→grade + interlocks)/`power_envelope`(DerateTable+PowerEnvelope)/`charge_progress`(ChargeProgressMonitor). 총 6 모듈
- **BmsTelemetry amendment (TASK-101 확장)**: DCL/CCL Option<f32> 필드 + `CURRENT_LIMIT_REPORTING` capability (12개째) 추가. validate/validate_for_capabilities 연동. +8 BMS tests
- **세션 #031**: **TASK-102 ContactorPort 완성** — 본질 결정 5건 사전 합의 후 Phase A~F 체계로 진행. `core/probe-device/src/contactor/{mod,types,port,stub}.rs` 모듈, 83 신규 tests, **988 tests 통과 (기준점 905 → +83)**, 0 failed, workspace clippy 0 errors, contactor fmt clean
- **본질 결정 (Contactor, #031)**: Q1 Bank + ContactorId enum / Q2 desired-state + feedback / Q3 BMS 독립 adapter 가능 / Q4 Main+Charge+Precharge(cap)+Custom(u8) / Q5 Interlock 상위 (TASK-103)
- **세부 결정 (사용자 승인)**: 
  - `is_conducting()` (Closed∪Welded, 에너지 흐름) vs `is_controllably_closed()` (Closed only, 제어권) 분리 — Welded "conducting but uncontrollable" 안전 semantic 명시
  - `Fault → Welded` 금지 — Fault state를 trap state로. weld 검출은 정상 운영 중에만. driver 재초기화 경로 강제
  - ContactorCapability 11개 (BMS와 동수): PRECHARGE / WELD_DETECTION / AUX_FEEDBACK / COIL_CURRENT_MONITOR / COIL_TEMPERATURE / CYCLE_COUNTING / CONTROLLER_TEMPERATURE / SUPPLY_VOLTAGE_MONITOR / CHARGE_SEPARATION_INTERLOCK / EMERGENCY_STOP_INPUT / REMOTE_RESET
  - ContactorProtectionFlags 12개 (4그룹: Coil 3 / Aux 2 / Sequence 3 / Controller 4), 전부 fault (BMS와 달리 informational state 그룹 없음)
  - 상수: COIL_TEMPERATURE_MIN_C=-40 / MAX_C=150 / COIL_CURRENT_MAX_MA=5000 / CONTROLLER_SUPPLY_VOLTAGE_MIN_V=9 / MAX_V=32 (외부 수정 X, 하드코드)
- **Stub 설계**: 이중 mutability 패턴 — `&mut self` (telemetry 주입/clear/inject) + `&self` + `Mutex<CommandState>` (desired state 기록, trait `&self` 계약 충족). 자동 전이 시뮬 배제 (테스트 결정성 우선), idle_frame factory, inject_weld/inject_fault 편의 제공
- **Trait object safety**: MinimalPort inline impl 로 default `reset_bank` 동작 독립 증명

---

## 이월 항목

- 환경 준비: protoc 로컬 설치, Docker 설치
- MS-004 Phase 3+: TASK-028A, TASK-029~043, TASK-039A
- MS-003 (Solution Server MVP): TASK-014~019 (병렬 진행 가능)
- MS-010: TASK-081~089A (ADR-006 세분화 완료)
- MS-011: TASK-090~098 (ADR-006 세분화 완료)

---

## 참조 세션 로그

| 세션 | 날짜 | 주요 내용 |
|------|------|----------|
| #001 | 2026-03-30 | Probe 프로젝트 착수, INT-001~002 상세 등록 |
| #002 | 2026-03-30 | INT-003~007 상세 등록·리뷰, 전체 Approved, 도메인 이관, deliverable_plan, 팀 구성 |
| #003 | 2026-03-31 | ADR 2건, requirement_spec, functional_spec, tech_stack 확정, 프론트엔드 전환 |
| #004 | 2026-03-31 | Gate 2 점검·통과, risk_register 8건, user_story 9건, Design Phase 진입 |
| #005 | 2026-04-01 | Git develop 브랜치, domain_model v1.1 (10BC/19Agg), 용어 일괄 반영 |
| #006 | 2026-04-02 | interface_contract v1.0 (5 gRPC/9 MQTT/~55 REST/WS 채널/WASM), OQ-DM-003 해소 |
| #007 | 2026-04-03 | ADR-003 (3계층 파이프라인), data_model v1.0, domain_model Approved, ui_spec v1.0, front-end-design, Cargo→Payload, 프론트엔드 라이브러리 확정 |
| #008 | 2026-04-04 | ui_spec 리뷰 6건, Storybook 세팅, 크로스플랫폼 규칙, Gate 3 통과, Build Phase 전환, 7MS/42Task |
| #009 | 2026-04-04 | TASK-001~005 완료 (workspace+proto+world+event+clock), 44 tests, 10 commits |
| #010 | 2026-04-04 | TASK-006~008 완료 (WASM+단위+통합), MS-001 Complete, 120 tests |
| #011 | 2026-04-04 | TASK-009~013 완료 (adapter+sim+robot+vda5050+통합), MS-002 Complete, 272 tests |
| #013 | 2026-04-05 | TASK-020~025 완료 (FK/IK 4타입+probe-math+DriveProfile), MS-004 Phase 1+2, 361 tests |
| #014 | 2026-04-05 | TASK-026~027B 완료 (모션 제어 Phase 2) + MS-009 등록, 403 tests, 5 commits |
| #015 | 2026-04-06 | TASK-028 프로세스 아키텍처, probe-runtime 크레이트, Algorithm Port Traits, 392 tests |
| #016 | 2026-04-06 | ADR-006 커버리지 검사, GAP 10건 해소, 신규 TASK 22건, MS-010/011 세분화 |
| #017 | 2026-04-07 | TASK-030/030A/031 구현, ADR-007/008/009, docs/algorithms/ 신설, 507 tests |
| #018 | 2026-04-08 | TASK-032 리서치, DWA→MPPI 전환, ADR-010, NPU/GPU 가속 아키텍처 |
| #019 | 2026-04-08 | TASK-034 센서 인터페이스 trait (3종 ScanData + ImuCapability + SensorHealth), 574 tests |
| #020 | 2026-04-09 | TASK-035/036/038 반사판 로컬라이제이션 + 퓨전 + TransformTree, 크레이트 분리, 668 tests |
| #021 | 2026-04-10 | ADR-013 Plugin Architecture (Phase 1) + ADR-014 Bundle Architecture (Phase 2) — 슬롯 단위 룰, C-2 카테고리, bundles/ + ControlProfile, ADR-004/006/011/012 amend, 674 tests |
| #030 | 2026-04-18 | clippy 잔여 4건 cleanup + TASK-101 BmsPort 완성 (`probe-device::bms` 모듈, 58 tests) + ADR-013 Amendment 2026-04-18, 905 tests |
| #031 | 2026-04-18 | TASK-102 ContactorPort 완성 — 본질 결정 5건 + Phase A~F 체계 + is_conducting/is_controllably_closed 분리 + Fault trap, 83 신규 tests → 988 tests |
| #032 | 2026-04-18 | TASK-103 본질 결정 Q1~Q9 + Step 1~5/10 — BmsTelemetry DCL/CCL + probe-robot 6 신규 모듈 (snapshot/health/envelope/mapping/power_envelope/charge_progress), 94 신규 tests → 1082 tests |
| #033 | 2026-04-18 | TASK-103 Step 6 — SafetyMonitor 리팩터 (`check(&BatteryStatus, &ContactorBankStatus, estop_active)`) + SocBand hysteresis + worst-wins 집계 + runtime/safety_thread 연동, 16 신규 tests → 1098 tests |
| #034 | 2026-04-18 | TASK-103 Step 7 — SafetyInputs snapshot + SharedHealthState + HealthDemand::from_signals 3축 매핑 + safety_thread 3 monitor 통합 + Step 6 리스크 1/3/5 해결 (Charging 회생 제동 허용, band-width validation, check() doc 보강) + BatteryStatus 멀티팩 확장 여지 메모, 37 신규 tests → 1135 tests |
| #035 | 2026-04-18 | TASK-103 Step 8 — VelocityShaper dynamic cap 결선 (`shape_with_envelope` + `tick_with_envelope` + `control_thread` envelope 플로우), `shape`/`tick` UNRESTRICTED delegate, accel cap 만 envelope 적용 (decel 은 profile 유지 — 브레이크 무게), velocity_factor 이중 적용, stale accel clamp, dead-zone vs effective max 상호작용 해소, `envelope_flows_into_control_loop` smoke test, 브레이크 power-logic 옵션 발굴 → MS-010 `TASK-089B` 후보, 23 신규 tests → 1158 tests |
