# Knowledge Base

> 축적된 인사이트 — 프로젝트 진행 중 습득한 지식과 패턴의 영구 저장소

---

## 목적

세션이 리셋되어도 **프로젝트에서 축적된 지식이 보존**되도록
핵심 인사이트, 패턴, 안티패턴을 기록한다.

- 복사한 대화 원문, 회의 메모, 외부 자료 전문은 `imported_context/`에 보관한다
- 이 문서에는 재사용 가치가 있는 요약된 인사이트만 승격해 기록한다
- 항목이 과도하게 늘어나면 주제별 통합 요약을 우선하고, 상세 근거는 로그/아카이브에 남긴다
- 특정 인사이트가 특정 Intent 또는 Milestone에서 나왔다면 관련 ID를 함께 기록한다

---

## 누적 / 분리 기준

- 이 문서는 **재사용 가능한 요약**만 남기는 곳이다. 같은 주제의 반복 발견은 새 행을 계속 추가하기보다 기존 행을 갱신하거나 통합 요약으로 압축한다.
- 길이 트리거: 빈 예시 행을 제외한 실질 항목이 **총 15개를 넘기면** 주제별 통합 요약 또는 분리 검토를 시작한다.
- 최근 참조 트리거: **최근 3개 세션 중 2개 이상**이 같은 주제, 같은 `INT-*`, 같은 `MS-*`만 반복 참조하고 나머지 항목은 계속 비참조라면 그 묶음을 별도 주제 단위로 분리 검토한다.
- 분리하더라도 이 문서는 전체 프로젝트 관점의 짧은 인덱스로 유지하고, 상세 내용은 주제별 문서나 관련 source 문서에서 이어간다.

---

## 기술적 인사이트

| # | 주제 | 관련 Intent | 관련 Milestone | 내용 | 출처 | 발견 날짜 |
|---|------|-------------|----------------|------|------|----------|
| 1 | 글로벌 경로 계획 알고리즘 비교 | INT-003, INT-004 | MS-004 | A*/JPS/Theta*/D* Lite/Hybrid A*/State Lattice/Field D* 8종 비교 → Cost-Aware A* + Hybrid A* 채택. JPS는 non-uniform costmap 부적합, State Lattice는 Hybrid A* 대비 이점 미미. 상세: ADR-007 | ADR-007, 세션 #017 | 2026-04-07 |
| 2 | SoC hysteresis delta 케미스트리 종속성 | INT-003 | MS-004 / MS-010 | `SafetyMonitor` 의 `BAND_HYSTERESIS_DELTA = 0.03` (3pp) 고정은 LiFePO4 (SoC 곡선 평탄 — 3pp 가 노이즈 안) 와 NMC/NCA 고C-rate 팩 (3pp 과도) 에서 부적절할 수 있음. **재검토 trigger**: `TASK-089B` (BrakePort + power-logic, MS-010) 또는 MS-010 의 실 BMS driver 통합 TASK 착수 시 첫 LiFePO4 팩 통합 단계. custom delta API 필요 시 `SafetyMonitor::set_band_hysteresis(delta)` 추가 고려 | TASK-103 RV-103-03 | 2026-04-18 |
| 3 | `SharedHealthState` Mutex 의 RT priority inversion 가능성 | INT-003 | MS-004 | `probe-runtime::thread::SharedHealthState` 는 `Mutex<MotionEnvelope>` + `Mutex<HealthDemand>` 로 16~48 byte payload. control_thread 가 RT priority 로 승격될 경우 `envelope()` lock 대기 중 safety_thread 에 의한 priority inversion 가능. **재검토 trigger**: `TASK-099` (AlgoThread → tokio task 전환) 착수 시. 대안: `arc-swap` / `seqlock` lock-free atomic snapshot 전환 | TASK-103 RV-103-04 | 2026-04-18 |
| 4 | clippy `--all-targets` warning 이중 계상 | 전 Intent | 전 Milestone (품질) | `cargo clippy --workspace --all-targets` 출력의 `^warning:` 총 라인 수 와 `"<crate>" (lib/lib test/...) generated N warnings` 의 크레이트 합 이 일치하지 않는다 (#039 실측: 537 vs 511 before, 247 vs 224 after — 차이 23~26건). 원인: 같은 prod 소스의 warning 이 `(lib)` 과 `(lib test)` 양쪽에서 재계상. **적용**: (a) Phase-level 트리아지 집계는 `generated N` 크레이트 기준으로 통일. (b) CI `-D warnings` gate 의 "0 warnings" 검증은 `--all-targets` 여부에 따라 수치가 다름을 인지 — Phase H 기준 문서에 명시. (c) 추정 문서 (Phase A Policy 단계) 는 `--all-targets` 포함/미포함을 명시해야 실측과의 gap 재현 가능 | TASK-123B 세션 #039 | 2026-04-20 |
| 5 | `float_cmp` triage — bit-exact sentinel vs. tolerance 분기 | 전 Intent | 전 Milestone (품질) | TASK-123C 착수 시 Phase C 계획서가 "`float_cmp` → `approx` 전환" 을 기본값으로 제시했으나, 실제 triage 결과 5건 중 5건 (probe-device 2 + probe-math 3) 이 모두 **bit-exact sentinel 비교** 로 판명됨: (i) `MountingPosition::ORIGIN.x == 0.0` — literal `0.0` 을 가진 const 읽기, (ii) `inverse_odometry_exact(..., dt=0) == (0.0, 0.0, 0.0)` — `if dt.abs() < DT_EPSILON { return (0.0, 0.0, 0.0); }` 단락 반환. Appendix C.3 "Float 비교" 매트릭스상 bit-exact sentinel 은 `#[allow(clippy::float_cmp)]` + RATIONALE 가 정답이며, `approx` 로 교체하면 오히려 "literal 0.0 이 변질되면 regression" 이라는 의도가 가려짐. **적용**: (a) Phase D~G 에서도 각 `float_cmp` 를 "production 계산 결과 vs. sentinel 반환" 으로 먼저 분류. (b) Task 계획서의 "X → Y 전환" 예측 문구는 실제 triage 결과에 따라 폐기 가능. (c) `approx = "0.5"` workspace dev-dep 도입은 첫 **non-sentinel** float 비교가 발견되는 Phase 로 연기. **Phase E 확인 (세션 #043)**: probe-localization-reflector + probe-perception-traversal-grid 의 `float_cmp` 는 **0건** — 반사판 알고리즘은 production/test 양쪽 모두 `.abs() < TOL` 패턴으로 이미 표현되어 clippy 트리거 자체가 없음. 인사이트 #5 의 "bit-exact sentinel vs. tolerance" 2분기 외에 "`float_cmp` 없음 (tolerance 패턴 기존 사용)" 이 3번째 분기로 존재할 수 있음을 확인. `approx` 도입 **3차 연기** — Phase F (navigation MPPI) 또는 Phase G (tests) 에서 재평가. **Phase F 확인 (세션 #044)**: probe-navigation-hierarchical-mppi + probe-runtime 의 `float_cmp` 는 4건 — 전부 bit-exact sentinel 로 판명: (i) A* `same_cell_returns_single_waypoint` — `plan()` early-return `PlannedPath { total_cost: 0.0 }`, (ii) MPPI `planner_deterministic_with_seed` — 같은 RNG seed → `assert_eq!(cmd1.linear, cmd2.linear)` bit-exact determinism, (iii) MPPI `goal_cost_activates_near_goal` — `GoalCost::cost` 가 `dist > threshold` 일 때 literal `0.0` 조기 반환. production cost fn 본체는 `total += ...` 누적 결과라 `float_cmp` 가 뜨지 않음. 시리즈 누적 (C+D+E+F = 47건 `float_cmp`) 중 **approx 후보 0건**. `approx` 도입 **4차 연기** — Phase G (probe-tests `adapter_determinism.rs`) 가 마지막 기회이며, 이마저도 bit-exact sentinel 로 판명되면 시리즈 전체가 `#[allow]` + RATIONALE 로 수렴하고 `approx` crate 추가가 불필요하다는 결론 가능. **Phase G 확인 — 최종 판정 (세션 #045)**: probe-tests (9) + vda5050 (8) + adapter (5) + adapter-sim (5) 의 `float_cmp` 27건 전부 bit-exact sentinel 로 판명 — 3 하위 패턴으로 분기: (i) **literal pass-through** 19건 — `TaskSpec` param / `AgvPosition` / JSON serde 로 주입된 literal 이 변환 없이 필드에 저장된 뒤 strict 비교 (e.g. `mapper.rs:238 assert_eq!(pos.x, 10.0)`), (ii) **paused-state snapshot** 4건 — Pause 인터럽트가 position 을 byte-for-byte 고정한다는 contract 를 검증 (`adapter.x() == x_moving`), (iii) **determinism** 3건 — `sim_adapter_position_determinism` 이 같은 seed=42 두 실행의 (x, y, battery) triple 이 byte-identical 해야 함을 검증 (tolerance 비교 시 determinism 회귀 은폐 가능). 특히 (iii) 는 `approx` 도입이 **부적절** — strict equality 자체가 의도된 invariant. 시리즈 누적 (C+D+E+F+G = 74건 `float_cmp`) 중 **approx 후보 0건**. **최종 결론**: `approx` crate 도입은 production path 에서 tolerance 비교가 처음 등장하는 시점 (TASK-123H 이후 또는 MS-005 진입 시) 으로 최종 이월. 현재까지의 전 코드베이스는 `float_cmp` 에 대해 `#[allow]` + RATIONALE 이 올바른 조치이며, 이 3 패턴 (literal pass-through / paused snapshot / determinism) 분류는 향후 clippy drift 시 즉시 참조 기준으로 사용. | TASK-123C 세션 #040, TASK-123E 세션 #043, TASK-123F 세션 #044, TASK-123G 세션 #045 | 2026-04-22 |
| 6 | Safety 판정의 driver 책임 경계 — 3-cause 분리 | INT-003 | MS-004 / MS-010 | SafetyMonitor는 **센서 값 판정**만 담당. 센서 데이터의 존재/부재는 **driver 책임**. 3-cause 분리: (1) **transient 패킷 손실** = driver의 last-known-good fallback (snapshot unwrap_or 패턴). (2) **sustained 통신 손실** = driver가 `CommunicationLost` flag emit → 기존 BMS-flag 경로로 Danger. (3) **센서 HW 고장** = driver가 `SensorFault` flag 또는 NaN/Inf → Emergency. **핵심**: serial 간헐 패킷 손실은 불가피한 인프라 현실이지, safety defect가 아님. SafetyMonitor가 이를 직접 처리하면 양성 패킷 손실에 false-positive Emergency 발생. ADR-005 Amendment #3 "Driver contract" 서브섹션에 4-path 결정표 기록. **적용 규칙**: Safety 판정 모듈 설계 시 "값 판정" vs "데이터 존재 판정"을 먼저 분리 — 후자는 driver 계층에 위임 | TASK-125 Q6 Human 재정의, 세션 #048 | 2026-04-23 |

---

## 효과적이었던 패턴

| # | 패턴 | 적용 맥락 | 관련 Intent | 관련 Milestone | 결과 | 출처 |
|---|------|----------|-------------|----------------|------|------|
| 1 | Single-thread ownership 불변식 debug-assert 패턴 | stateful mutator (예: hysteresis latch) 의 "단일 caller" 불변식을 `&mut self` 만으론 강제 못함 (ownership transfer 가능). lazy thread_id capture + subsequent call `debug_assert_eq` 로 debug 빌드에서 pin, release 는 ownership 신뢰 → 저비용 패턴. `#[cfg(debug_assertions)]` conditional field + guard block. `SafetyMonitor::check` 에 적용 | INT-003 | MS-004 | 다중 thread 호출 즉시 panic, release 제로 오버헤드. 미래 추가 caller 등장 시 즉각 회귀 탐지 | TASK-103 RV-103-07 세션 #037 |
| 2 | Hardware wiring polarity 를 driver 뒤로 숨기는 **meaning-based Port API** | 같은 물리 동작에 대해 정반대 전기 동작이 존재하는 장치 (off-브레이크 = 전원 차단 시 engage, on-브레이크 = 전원 인가 시 engage / 또는 NO/NC 릴레이, active-high/low GPIO, etc.). 소비자가 polarity 를 분기하면 **추상화 실패** — 하드웨어 조합 × 폴리시 조합으로 branch 폭발. 대신 Port trait 는 `desired=Engaged/Released` 같은 **의미 기반** 명령만 노출하고, driver 가 내부적으로 polarity 매핑을 수행. polarity 정보는 `Capability::POWER_LOGIC_REPORTING` 같은 reporting-only bit 로만 노출. 이 구조가 **fail-safe semantic 을 자연 보존** — off-브레이크 driver 는 connection 끊김 = 소비자의 `desired=Engaged` 가 유지되어 hardware 레벨에서 자동 engage. on-브레이크 driver 는 `health=Degraded` 로 보고, 상위 safety 정책이 처리. `BrakePort` / 향후 `EStopPort` / `IndicatorPort` / `ProtectiveStopPort` 에 동일 패턴 적용 | INT-003 | MS-010 | `BrakePort::set_desired_state(id, Engaged)` + `BrakeCapability::POWER_LOGIC_REPORTING` + `BrakePowerLogic::{SpringEngaged, PowerEngaged}` enum (reporting only). 소비자 코드는 polarity 에 대해 무지. ISO 13849 / IEC 60204-1 fail-safe 설계 실무와 부합. **적용 규칙**: Port API 설계 시 "같은 물리 의미 vs 반대 전기 동작" 존재 여부를 먼저 확인 — 있으면 의미 기반 API + driver 내 polarity 매핑 + reporting-only capability 조합 | TASK-089B 세션 #050 |
| 4 | **행동 요약 포트 vs device-level 텔레메트리 포트 — 두 패턴 공존** | probe-device에 두 가지 Port 설계 패턴이 공존한다. **(1) Device-level 텔레메트리 포트** (BmsPort, BrakePort, ContactorPort, ScannerPort, ImuPort, VisionPort, IoMapPort — 7종): Telemetry + Snapshot + Capability-gated 필드 + `validate()` + 풍부한 타입 체계. 소비자가 raw 센서 데이터 / 디바이스 상태를 직접 읽음. **(2) 행동 요약 포트** (ProtectiveStopPort, PowerStatePort, IdentificationPort, IndicatorPort, PositionFeedbackPort — 5종): Telemetry frame **없음**. 소비자가 bool / scalar / Option 질의만. 시스템 레벨 질문 ("정지해야 하나?", "운행 가능?", "식별된 엔티티?", "위치?") 에 대한 답. **판단 기준**: 소비자가 "raw 데이터를 받아서 가공"하면 텔레메트리 포트, "단순 yes/no 또는 scalar 값"이면 행동 요약 포트. **IndicatorPort 특수성**: 5개 행동 요약 포트 중 유일한 **출력(command) 포트** — `set_mode(&self, IndicatorMode)` + interior mutability (Mutex). 나머지 4개 + 7개 텔레메트리 포트는 모두 입력(query) 포트. **적용 규칙**: 신규 Port 설계 시 먼저 "소비자가 무엇을 묻는가?" 로 패턴 결정. ADR-012 Layer 2 (하드웨어 확장) 는 행동 요약 포트 위에 텔레메트리를 얹는 구조 (e.g., `EStopHardware: ProtectiveStopPort` + raw distance data) | INT-003 | MS-010 | TASK-107/108 (세션 #055) 에서 확립. 12 Port 체계에서 7:5 비율로 공존. IndicatorPort 의 `&self` + Mutex 는 `BrakePort::set_desired_state` 선례 답습 | TASK-107, TASK-108, 세션 #055 | 2026-04-25 |
| 5 | **enum 긴급도 순서 + `derive(Ord)` — `min()` 추출 패턴** | 안전 / 우선순위 도메인의 enum 에서 variant 선언 순서를 **긴급도 순** (가장 긴급한 것 = 가장 작은 discriminant) 으로 배치하고 `derive(PartialOrd, Ord)` 를 추가하면, `violated_zones.iter().min()` 으로 가장 긴급한 항목을 추출할 수 있다. Rust 의 `derive(Ord)` 는 variant 선언 순서를 discriminant 로 사용하므로 추가 코드 없이 동작. **적용 사례**: `SafetyZone { HardwareProtective(0), SoftwareProtective(1), Warning(2), Custom(u8)(3+) }` — 물리 Reset 필요(가장 긴급) < 자동 재개 < 감속 권고 < 앱 정의. **적용 규칙**: (a) enum 이 "여러 개 중 가장 심각한 것을 선택" 하는 aggregation 패턴에 사용될 때만 Ord 추가. (b) 단일 소스 설정 포트 (IndicatorMode 등) 에는 불필요. (c) `Custom(u8)` variant 가 있으면 항상 마지막에 배치 — 앱 정의 항목이 표준 항목보다 낮은 우선순위를 갖도록. (d) Human 도메인 지식 기반 — 학술적 분류 (Warning/ProtectiveField) 보다 현장 운영 기준 (reset 메커니즘) 이 실용적 | INT-003 | MS-010 | `SafetyZone` 에 적용. Human 리뷰에서 Warning 추가 + 순서 확정 + `Ord` derive 도입 | TASK-107 Human 리뷰, 세션 #055 | 2026-04-25 |
| 6 | **dual-axis `converge_to` helper — 다축 수렴 검증 패턴** | Safety 통합 테스트에서 여러 축 (thermal / charge / service / 전체) 의 수렴을 검증할 때, 축별 검증 closure를 받는 `converge_to(rig, expected_grade, demand_pred, note)` helper 사용. `demand_pred: impl Fn(&HealthDemand) -> bool` 로 시나리오별 관심 축만 지정하여 축간 오염(crosstalk) 방지. 미검증 축은 "clean" 상태 유지를 별도 assert로 확인. **적용 규칙**: 다축 상태 머신 통합 테스트 설계 시 (a) 축별 독립 closure 전달, (b) 관심 축 외 clean 교차 검증, (c) 10× flake-free 기준 | INT-003 | MS-004 | TASK-103R S-6~S-9 시나리오에 적용. SoC recovery / Critical→Emergency / multi-axis mix / battery-state release 4개 시나리오 전부 `converge_to` 기반 | TASK-103R 세션 #049 | 2026-04-23 |
| 7 | **slot 모듈 분리 시 공통 types.rs 최소화** | 단일 파일을 slot 모듈로 분리할 때, 공통 types.rs에는 **2개 이상 slot이 실제 사용하는 타입만** 남기고 domain-specific 타입은 각 slot/types.rs로 이동. top-level `lib.rs` re-export를 유지하면 호출처 변경 최소화. **적용 사례**: `sensor.rs` (1252 lines) → `scanner/` + `imu/` 분리 시 `types.rs` 754→210 lines (3종만: SensorStatus / SensorHealth / MountingPosition). 호출처 4곳 중 1줄만 변경. **적용 규칙**: (a) 공통 types.rs에 올릴 기준 = "2+ slot이 import", (b) 1개 slot만 사용하는 타입은 해당 slot/types.rs, (c) top-level re-export 불변식 유지 → 외부 소비자 touch 최소 | INT-003 | MS-010 | TASK-081C에서 확립. types.rs 71% 축소, 호출처 touch 1줄 | TASK-081C 세션 #052 | 2026-04-24 |
| 8 | **YAGNI 해제 조건을 Essence Q에 명시** | 결정을 YAGNI로 연기할 때, Essence Q 문서에 **해제 트리거 조건**을 명시적으로 기록. 조건이 발동하면 연기된 결정이 committed action으로 전환되며 full traceability 확보. **적용 사례**: TASK-081C Q1 "Point3D / CameraIntrinsics는 scanner/types.rs 유지 — **VisionPort 설계 시 재평가**". TASK-081B Q5에서 VisionPort 실제 설계 → 조건 발동 → `crate::types` 공용 승격. **적용 규칙**: (a) YAGNI 연기 결정에 반드시 "~하면 재평가" 트리거 문구 포함, (b) 후속 TASK Essence에서 트리거 발동 여부를 명시적으로 확인, (c) 트리거 텍스트가 발동 이벤트와 textually identical하면 판단 모호성 0 | INT-003 | MS-010 | TASK-081C Q1 → TASK-081B Q5 연쇄에서 검증. zero caller disruption (re-export 유지) | TASK-081B/C 세션 #052/#053 | 2026-04-24 |
| 3 | **Supertrait 로 Port 공통 메타 추출 (선례 N개 이후 수확)** | 동일 카테고리의 Port trait N개가 각자 독립적으로 같은 시그니처의 메서드 세트 (`device_id() / update_rate_hz() / health()` 등) 를 노출한 상태에서, **선례가 3개 이상 누적되면** 공통 supertrait 로 추출. **너무 일찍 추출하면**: 첫 Port 설계 시에 추상화할 정보가 부족 — 두 번째·세 번째 Port 가 등장하며 "어? 얘도 저거 필요하지" 식의 추가가 있어야 공통집합이 드러남. **너무 늦게 추출하면**: N 이 커질수록 호출처·Stub·문서·테스트 중복이 기하급수적 증가. **수확 타이밍**: 같은 카테고리 N=3 시점 + 공통 메서드 시그니처가 **바이트 단위로 동일** 확인 필수. 바이트 단위 비동일 (예: `update_rate_hz` 가 한 곳은 `f32` / 다른 곳은 `f64`) 은 먼저 통일 PR → 그 다음 supertrait 추출 2-step. **Rust 구현 규칙**: supertrait 메서드는 `impl SuperTrait for X` 블록, subtrait 전용 메서드는 `impl SubTrait for X` 블록 — 같은 `impl` 에 섞을 수 없다. edition 2024 는 trait upcasting 안정화 → `Box<dyn SubTrait>` → `&dyn SuperTrait` 자동 cast 가능. **소비자 touch 최소화**: 소비자가 Port 를 직접 dispatch 하지 않고 snapshot/telemetry 경유면 (probe-robot 의 `BatteryStatus` / `ContactorBankStatus` 처럼) supertrait 전환의 외부 영향은 0. **적용 규칙**: (a) Port trait 신규 설계 시 공통 메서드를 즉시 supertrait 로 만들지 말 것 — 3번째 Port 의 설계 요구가 나올 때까지 기다린다. (b) 추출 시점에 *ADR 없이도* 진행 가능 — 구현 세부 규칙이므로. (c) Phase-series 로 분할 (supertrait 흡수 / 신규 Port 설계 / 크레이트 해체) 하여 위험 범위 최소화 | INT-003 | MS-010 | TASK-081A 에서 `DeviceInfo` supertrait 를 `BmsPort` + `ContactorPort` + `BrakePort` 3종에서 흡수. 단일 세션 A→B→C 완료, 호출처 touch 0, workspace 1247 → 1255 tests (+8), clippy 0 warnings. 향후 `VisionPort` / `IoMapPort` / `ProtectiveStopPort` / `PowerStatePort` 등 신규 Port 는 처음부터 `: DeviceInfo` 로 선언 | TASK-081A 세션 #051 |

---

## 안티패턴 / 함정

| # | 안티패턴 | 발생 맥락 | 관련 Intent | 관련 Milestone | 교훈 | 출처 |
|---|---------|----------|-------------|----------------|------|------|
| 1 | | | `INT-NNN` (해당 시) | `MS-NNN` (해당 시) | | 세션 로그 / ADR / 문서 |

---

## 외부 참고 자료

| # | 제목 | 출처 | 요약 |
|---|------|------|------|
| 1 | AWS AI-DLC | [link](https://prod.d13rzhkk8cj2z0.amplifyapp.com/) | AI-Driven Development Lifecycle 방법론 |

---
