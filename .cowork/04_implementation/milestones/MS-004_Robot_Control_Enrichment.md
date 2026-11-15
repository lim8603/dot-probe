# MS-004: Robot Control Enrichment

> RobotRuntime 골격 위에 실차 운용에 필요한 정밀 제어를 채운다 — 키네마틱스, 모션 제어, 프로세스 아키텍처, 네비게이션, 로컬라이제이션, 시스템 인프라.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-004 |
| 관련 Intent | INT-003 (Robot Control), INT-004 (Fleet) |
| 관련 ADR | ADR-005 (ISO 3691-4 안전 속도 제한 + Amendment 2026-04-18 post-TASK-103), ADR-006 (Port Architecture), ADR-013 (Slot Layout + Amendment 2026-04-18) |
| 의존 | MS-002 |
| 상태 | **In Progress** — 진행 중 Task 없음 · 남은 것 = Planned 3(TASK-040 · 041 · 099) · 닫을지 판정 필요(#438) |
| Task 범위 | TASK-020 ~ TASK-041 + TASK-099~103 (Phase 7 제거 → MS-012 이관) |
| 테스트 | **1162 tests (누적, Phase 5 TASK-103 Review 완료 시점)** |
| 세션 | #012 (도메인 분석), #013 (Phase 1+2), #014 (Phase 2 완료), #015 (Phase 2.5), #017 (Phase 3), #018 (Phase 3 완료), #019 (Phase 4 시작), #030~037 (Phase 5 TASK-101/102/103) |

---

## 배경 및 의도

### 해결하려는 문제

MS-002에서 RobotRuntime의 골격(상태머신, 기본 플래너, Differential FK)을 만들었으나, 실제 AGV/AMR 운영에 필요한 정밀 제어 알고리즘이 빠져 있다. **리서치로 데이터를 수집하고, 우리에 맞게 재설계한다.**

### 도메인 분석 결과 (세션 #012)

- 6개 영역 심층 분석 (원문 로컬 보관)
- 35개 스레드 + 30개 mutex → 관리 불가 → 프로세스 아키텍처 재설계 필요
- 키네마틱스 4타입, 모션 제어, 경로 추종, 로컬라이제이션 등 구현 대상 식별
- MS/TASK 리넘버링 (8MS/66TASK 체계 확립)

---

## Phase 구조 (6단계)

> Phase 7 (고급 위치 추종: TASK-042/043)은 INT-008/MS-012로 이관됨.

### Phase 1: 키네마틱스 (TASK-020~024) — Done

4종 드라이브 타입의 순기구학/역기구학 완전 구현.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-020 | FK/IK 전 타입 보강 | Done | ForwardKinematics trait + 4 구현체, 편심 오프셋, ICC |
| TASK-021 | Mecanum 3축 속도 벡터 | Done | Y축 strafing + 바퀴 위치 기반 omega |
| TASK-022 | DoubleSteer ICC 곡선 주행 | Done | 6종 DriveMethod, 좌표 분리 |
| TASK-023 | SingleSteer 편심 오프셋 + PID | Done | 실차 정밀도, 조향 PID |
| TASK-024 | probe-math 유틸 크레이트 | Done | 각도, 좌표, 거리, 기하, 오도메트리 |

### Phase 2: 모션 제어 (TASK-025~027 §B) — Done

비대칭 가감속, S-curve, ISO 3691-4 안전 속도 제한, 케이블 보호.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-025 | DriveProfile 시스템 | Done | DriveMethod/DriveCommand, 모드별 프로필 |
| TASK-026 | 비대칭 가감속 + 도착 감속 | Done | 4사분면 ramp, arrival_speed_limit |
| TASK-027 | 안전 속도 제한 | Done | ISO 3691-4, SafetySpeedLimit, ADR-005 |
| TASK-027 §A | S-curve jerk-limited 프로필 | Done | 8 km/h 고속 AGV 적재물 안전 |
| TASK-027 §B | 조향 케이블 보호 | Done | max_angle ±98°, 3단계 readiness |

### Phase 2.5: 프로세스 아키텍처 (TASK-028, 099) — Done (099 Planned)

멀티스레드 제어 아키텍처 + Algorithm Port Traits.

| Task | 제목 | 상태 | 핵심 산출물 |
|------|------|------|------------|
| TASK-028 | 프로세스 아키텍처 | Done | probe-runtime 크레이트, RT 3스레드 + tokio, 25 tests |
| TASK-099 | AlgorithmThread → tokio task 전환 확인/리팩터링 | Planned | ADR-006 §2 정합성 검증 (구 TASK-028A) |

### Phase 3: 네비게이션 (TASK-029~033) — Planned

> 📌 **구현 전 ADR-006 §1.1 (알고리즘 Port) 참조** — NavigationPort/PerceptionPort trait 기반으로 구현.

| Task | 제목 | 상태 |
|------|------|------|
| TASK-029 | TraversalGrid + Layered Architecture (Static/Dynamic/Inflation) | Done |
| TASK-030 | A* Path Planner | Planned |
| TASK-031 | 경로 보간 + Savitzky-Golay 스무딩 | Planned |
| TASK-032 | MPPI Local Planner + Cost Function 시스템 | Planned |
| TASK-033 | Node-Link 그래프 + 5-Node 슬라이딩 윈도우 | Planned |

### Phase 4: 위치 추종 (TASK-034~036) — In Progress

> 📌 **ADR-006 §1.2 (디바이스 Port) 참조** — TASK-034는 로컬라이제이션용 최소 센서 인터페이스만 정의. 전체 DeviceInfo + 카테고리 Port 확장은 MS-010 Phase 1에서 수행.

| Task | 제목 | 상태 |
|------|------|------|
| TASK-034 | 센서 인터페이스 trait — 3종 ScanData + ImuCapability + SensorHealth | Done |
| TASK-035 | 반사판 기반 로컬라이제이션 | Planned |
| TASK-036 | SBRH 하이브리드 (반사판+SLAM) | Planned |

### Phase 5: 시스템 인프라 + BMS (TASK-037~039, 100~103) — Planned

> 📌 **구현 전 ADR-006 §2, §4 참조** — 스레드/태스크 아키텍처, 크레이트 구조 정합성 확인.
> 📌 **BMS**: 디바이스 GAP 분석(세션 #019)으로 MS-004에 삽입. 배터리는 모션 제어 직결 (저배터리 감속 → 충전 복귀).

| Task | 제목 | 상태 |
|------|------|------|
| TASK-037 | 알람 시스템 (AlarmGrade 5단계 + Debounce + AlarmManager) | Done |
| TASK-038 | TransformTree (map→odom→base_link) | Done |
| TASK-039 | 필터 크레이트 (ScalarFilter + Ewma/Lwma + PoseFilter) | Done |
| TASK-100 | probe-system (OS 모니터링 유틸: 정규화 지표, sysinfo 래핑) | **Done** (2026-04-22 #047 + mid-session redesign, 6 files +~900 LOC, 27 신규 tests, workspace 1189 tests, clippy 0 warnings, Q7 플랫폼 의미 정규화 도입) |
| TASK-101 | BmsPort trait (SoC/SoH/전압/전류/셀 온도/보호 플래그 23) | Done (+Amendment 2026-04-18 #032 — DCL/CCL + CURRENT_LIMIT_REPORTING) |
| TASK-102 | ContactorPort (Main/Charge contactor 이중화 제어) | Done |
| TASK-103 | BMS/Contactor → Safety Degrade + Charge/Health Demand Signal (저배터리 감속 + 가속 derate + Interlock + 충전/격리 요청 신호) | **Done (2026-04-18 #037)** |
| TASK-103 §R | Safety Integration Test Scenarios 확장 (recovery / multi-axis mix / BatteryStateBlocksMotion release / Critical→Emergency 이행) | **Done (2026-04-23 #049)** — 단일 세션 Phase A → C → D 완료. S-6/S-7/S-8/S-9 4 신규 시나리오 + `climb` → module-level `converge_to(rig, grade, demand_pred, note)` helper 승격 + scenario 5 refactor. Q3 (b) 현 `ServiceDemand` 우선순위 유지 (code 수정 없음). RV-103-06 Resolved. workspace 1209 → **1213 tests** (+4). 각 신규 시나리오 10× flake-free. clippy 0 warnings 유지 (Appendix C.8 regression-gate) / fmt clean. 상세 `tasks/TASK-103.md` |
| TASK-124 | probe-system I/O saturation (Linux PSI + Windows PDH) | **Done** (2026-04-22 #047, io_backend.rs ~300 LOC, workspace 1192 tests, clippy 0, `unsafe_code` 예외 Appendix C.9 선례 적용) |
| TASK-125 | Thermal Safety Grade 독립 경로 (RSK-009) — SafetyMonitor 가 `max_cell_temp_c` 연속값 직접 판정, BMS flag 와 worst-wins 독립 bump | **Done (2026-04-23 #048)**. ADR-005 Amendment #3 수반. Phase A~E 모두 완료. `SafetyMonitor::classify_thermal` + `ThermalBand` + `set_thermal_thresholds` API (배터리 모델별 UI 튜닝), 2°C Danger→Warning hysteresis, NaN/Inf → Emergency, serial 간헐 패킷 손실은 driver 책임 (Q6 세션 내 Human 재정의). 단위 16 (probe-robot) + 통합 1 (probe-tests `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` 10× flake-free). workspace 1192 → **1209 tests**. clippy 0. RSK-009 Closed, TASK-103 RV-103-01 Resolved |

### Phase 6: 고급 경로 계획 (TASK-040~041) — Planned

| Task | 제목 | 상태 |
|------|------|------|
| TASK-040 | SMAC Lattice Planner | Planned |
| TASK-041 | 드라이브 타입별 경로 추종 | Planned |

### Infra / Quality: Workspace Pedantic Drift 전량 정리 (TASK-123 §A–H) — In Progress (Phase C Done)

> 📌 **활성 milestone 귀속 (실제 영향 범위는 workspace 전체)**. 2026-04-04 TASK-001 부터 누적된 `clippy::pedantic="warn"` drift 를 정식으로 정리 + CI 에 `-D warnings` gate 수립.
> 📌 Essence (Q1~Q7, 세션 #038 Human 승인): Hybrid 전략 / No ADR / `coding_convention.md` Appendix C / minimal `#[allow]` scope / mandatory rationale / `approx` crate for test float_cmp / SAFETY-style cast comments / tests 포함.
> 📌 실측: 세션 #039 baseline 기준 **537 warnings** (TASK-123 §A 추정 ~400보다 +137). Phase B auto-fix 후 **247 warnings** (-290, -54%). Phase C 완료 후 probe-device + probe-math 0 warnings, 잔여 약 211 (세션 #040). 잔여는 Phase D~G 에서 수동 트리아지.
> 📌 세션 #040 인사이트: 계획서가 "approx crate 첫 도입 예상" 이었으나, 실제 triage 시 `float_cmp` 5건이 모두 **bit-exact sentinel 비교** (const literal 읽기 / `if x==0 { return 0.0 }` 단락) 로 확인 → `#[allow]` 처리가 Appendix C.3 상 올바름. `approx` 는 첫 non-sentinel 비교 지점으로 도입 연기.

| Task | 제목 | 상태 |
|------|------|------|
| TASK-123 §A | Phase A — Policy & Convention (Appendix C 확정 + 시리즈 등록) | **Done** (2026-04-20 #038) |
| TASK-123 §B | Phase B — Workspace auto-fix pass (537→247, 39 files, 1162 tests 유지) | **Done** (2026-04-20 #039, `c3b3a42`) |
| TASK-123 §C | Phase C — probe-device (7) + probe-math (6) = 13 잔여 → 0 | **Done** (2026-04-20 #040) |
| TASK-123 §D | Phase D — probe-robot (54 → 0, 10 files +118/-14, 1162 tests 유지) | **Done** (2026-04-20 #041) |
| TASK-123 §E | Phase E — probe-localization-reflector (18) + probe-perception-traversal-grid (25) = 43 → 0, 1162 tests | **Done** (2026-04-20 #043) |
| TASK-123 §F | Phase F — probe-navigation-hierarchical-mppi (34) + probe-runtime (45) = 79 → 0, 9 files +162/-19, 1162 tests | **Done** (2026-04-20 #044) |
| TASK-123 §G | Phase G — probe-tests (9) + vda5050 (8) + adapter (5) + adapter-sim (5) + event (2) + filter (1) = 30 → 0, 10 files +77/-0, 1162 tests, approx 5차 연기 (최종) | **Done** (2026-04-22 #045) |
| TASK-123 §H | Phase H — Final Verification + CI Gate + 101 `#[allow]` 전수 감사. 14건 실제 조치 (unnecessary 1 제거 + SAFETY 9 + RATIONALE 3 + false-pos 7). workspace 537 → 0 warnings 시리즈 종결, Appendix C.8 Verified pin, proto auto-gen 예외 C.9 명시 | **Done** (2026-04-22 #045) |

### ~~Phase 7: 고급 위치 추종~~ → **MS-012로 이관**

TASK-042 (2D LIO), TASK-043 (3D LIO)은 알고리즘 구현체로서 INT-008/MS-012 "Advanced Localization Algorithms"로 이관됨. MS-004는 6 Phase로 축소.

---

## tick 파이프라인 (Phase 2.5 기준)

```
planner(+arrival decel) → safety_limit.apply() → VelocityShaper(+S-curve)
  → SteeringServo(+cable protect) → Motor → FK → Localization
```

---

## 참고 문서

- 6영역 도메인 분석 원문 (로컬 보관)
- ADR-005: ISO 3691-4 이중 제한
- ADR-006: Robot Port Architecture (프로세스 아키텍처, Algorithm Port)
- 세션 #012~015: 구현 상세 로그
