# TASK-103R: Safety Integration Test Scenarios 확장

| 항목 | 내용 |
|------|------|
| Task ID | TASK-103R |
| 관련 Milestone | MS-004 (Phase 5 시스템 인프라 보강) |
| 관련 ADR | ADR-005 본문 · ADR-005 Amendment #2 · ADR-005 Amendment #3 (TASK-125 수반) |
| 관련 Risk | TASK-103 RV-103-06 Landing |
| 관련 Intent | INT-003 |
| 담당 | Sage (통합 테스트) |
| 상태 | **Done (2026-04-23 #049)** |
| 시작일 | 2026-04-23 (#049) |
| 완료일 | 2026-04-23 (#049) |
| 의존 | TASK-103 (Done) · TASK-125 (Done — thermal ladder 선점) |
| 후속 의존자 | MS-005 통합 E2E 테스트 (Fleet 경계 포함) 는 별도 TASK, 본 TASK 는 Safety 단독 integration 커버리지만 담당 |

---

## 의도

TASK-103 Review (세션 #037) 에서 식별된 **RV-103-06** — 당시 probe-tests 통합 시나리오 4건만 존재, 얕은 커버리지 — 을 해소한다. `core/probe-tests/src/safety_bms_integration.rs` 에 다음 4개 시나리오를 추가하여 recovery / Critical→Emergency / axis 독립 / state release 경로를 증명한다.

**본 TASK 는 Safety 단독 integration 커버리지**. Fleet 배정/통신 경로와의 통합 E2E 는 MS-005 의 TASK-051 (Fleet Server E2E) 영역이며 본 TASK 범위 밖이다.

---

## 본질 결정 (Human 승인, 2026-04-23 #049)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** Scope | **S-6/S-7/S-8/S-9 4건**. 원 TASK-103R scope (a~e) 중 (c) "thermal 연속 ladder" 는 TASK-125 Phase D 의 `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` 로 선점 완료 — 본 TASK 에서는 추가 ladder 안 만듦, cross-reference 만 유지 | TASK-125 Phase D 가 flag 미발동 thermal ladder (25→47→52→57→62°C) 로 RSK-009 회귀를 이미 커버. 동일 주제 중복 회피 |
| **Q2** Critical→Emergency 이행 semantic | **ladder-down 자동 복구** (현 pure mapping, latch 아님). `THERMAL_RUNAWAY` flag clear 시 Critical 해제 → 여전히 `max_cell_temp=65°C` 면 TASK-125 독립 경로가 Emergency 유지 → 냉각에 따라 Danger → Warning → None ladder-down | `AlarmGrade` enum doc ([types.rs:227-232](../../../core/probe-robot/src/types.rs#L227-L232)) — Emergency 는 "recoverable once triggering condition clears", Critical 은 "NOT automatically recoverable, higher priority than Emergency so `highest_grade()` does not let Emergency clear mask Critical". `check()` 매 tick pure mapping 이라 flag clear 즉시 반영 |
| **Q3** S-8 multi-axis mix semantic | **현 `ServiceDemand` 우선순위 유지 — `ChargerNotProgressing > CalibrationInvalid` ([health.rs:373-375](../../../core/probe-robot/src/health.rs#L373-L375))**. code 수정 **없음**. S-8 assertion 은 **axis 독립성 검증** 으로 재정의: `CALIBRATION_INVALID` flag + 5분 stagnation 동시 → `AlarmGrade=Warning` (calibration 경로) + `ServiceDemand=ChargerNotProgressing` (stagnation 경로) 동시 surface, 두 축 독립 | `CalibrationInvalid` 는 이미 AlarmGrade=Warning 으로 별도 surface 됨. ServiceDemand 에서도 우선순위를 얻으면 중복. 충전 경로 막힘은 unrecoverable resource exhaustion 이므로 fleet dispatch 우선순위가 더 명확. TASK-125 Phase D 의 axis 독립성 검증 패턴 재사용 |
| **Q4** S-9 tick latency 검증 정밀도 | **기존 `wait_until` polling 재사용**. "결국 풀린다" (deadlock 아님) 만 증명. tick-accurate latency 측정은 본 TASK 범위 밖 | S-9 본질은 `BatteryStateBlocksMotion` rule 의 release gating 증명, 아니라 tick 타이밍 회귀. tick latency 는 MS-005 통합 성능 테스트 영역 |
| **Q5** 파일 배치 | **기존 `safety_bms_integration.rs` 에 append**. 현 5 scenarios + 4 신규 = 9 scenarios, ~700 LOC | 전 시나리오가 `SafetyTestRig` + `wait_until` + `discharging_at_soc` / `charging_at` fixture 공유. 분리 시 helper 중복 또는 별도 mod 분리 필요 — 이득 < 비용 |
| **Q6** `climb` helper rename | **`climb` → `converge_to(rig, grade, demand, max_ticks)`** (방향 중립 naming). S-6 (SoC 상승 → grade 하강) 에도 재사용 가능 | TASK-125 Phase D 의 `climb` 은 상승 수렴 뉘앙스라 S-6 ladder-down 에 부적합. 수렴 대기가 본질. rename 범위 = scenario 5 (1 호출지) + S-6/7 신규 |
| **Q7** 검증 기준 | +4 통합 시나리오 → workspace 1209 → **1213 tests**. 10× flake-free. clippy 0 warnings 유지 (Appendix C.8 regression-gate). fmt clean. 코드 변경 없으므로 단위 테스트 증가 없음 | TASK-125 Phase D 선례. integration 시나리오 당 10× repeat (`cargo test <name> -- --test-threads=1` × 10) flake-free |

---

## 시나리오 상세

### S-6 — `scenario_soc_recovery_hysteresis_upward`
- **원 scope**: (a) SoC recovery hysteresis upward transition
- **흐름**: `SoC` 0.05 (Danger) → 0.18 → 0.22 → 0.30 (None) ladder-up
- **검증**: 3pp hysteresis (Caution 20↔23%, Warning 15↔18%) 로 Danger → Warning → Caution → None 로 단계적 하강. **낙관적 early-release 방지** — 임계 바로 위에서 상승 중단 시 이전 등급 유지
- **helper**: `converge_to` 재사용

### S-7 — `scenario_critical_releases_to_emergency_on_flag_clear`
- **원 scope**: (b) Critical→Emergency 이행 (THERMAL_RUNAWAY 해제)
- **흐름 (4-step ladder-down)**:
  | 시점 | `max_cell_temp` | `THERMAL_RUNAWAY` flag | 기대 grade |
  |------|-----------------|----------------------|----------|
  | t0 | 65°C | assert | Critical (worst-wins — Emergency mask 못 함) |
  | t1 | 65°C | clear | **Emergency** (TASK-125 독립 경로 60°C 초과) |
  | t2 | 55°C | — | Danger |
  | t3 | 48°C | — | Warning (2°C hysteresis 유지, 50°C - 2 = 48°C) |
- **검증**: Critical 해제 후 thermal 독립 경로 ladder-down 이 정상 작동 (TASK-125 효과 증명). flag-only 의존이던 과거 회귀 방지

### S-8 — `scenario_multi_axis_mix_calibration_and_charger_not_progressing`
- **원 scope**: (d) multi-axis mix
- **흐름**: `BmsProtectionFlags::CALIBRATION_INVALID` 상태로 5분 charge stagnation (timestamp_ms += 300_000)
- **검증 (axis 독립)**:
  - `AlarmGrade = Warning` (CALIBRATION_INVALID 가 BMS flag → Warning 경로)
  - `ServiceDemand = ChargerNotProgressing` (stagnation 경로, 현 우선순위 > CalibrationInvalid)
  - ThermalDemand = None, ChargeDemand = None (오염 금지)
  - 두 축이 **동시 surface** 되는지가 핵심 — 한 축이 다른 축을 mask 하지 않음

### S-9 — `scenario_battery_state_blocks_motion_release_timing`
- **원 scope**: (e) `BatteryStateBlocksMotion` 해제 타이밍
- **흐름**: `ChargeState::PreCharging` → motion factor 0 검증 → `ChargeState::Idle` 전환 → factor 복원 검증
- **검증**: `BatteryStateBlocksMotion` rule (`PreCharging|Balancing|Fault` 시 motion 금지) 이 **state 전환 후 release 됨** (`wait_until` deadlock 아님 증명). factor 복원 타이밍은 tick 수 측정 아닌 convergence 만

---

## Phase 구성

| Phase | 내용 | 예상 산출물 | 상태 |
|-------|------|----------|------|
| **A** | Essence Q1~Q7 Human 승인 + TASK-103R.md 신규 + task_registry 상태 전이 | TASK-103R.md, task_registry, MS-004, project_state, my_state, session log | **Done (2026-04-23 #049)** |
| ~~B~~ | ~~(Q3 결정 → code 필요 시) ServiceDemand 우선순위 조정~~ | ~~code~~ | **N/A — Q3 (b) 현 구현 유지로 code 수정 없음** |
| **C** | S-6 / S-7 / S-8 / S-9 4 시나리오 구현 + `climb` → `converge_to` module-level helper 승격 + scenario 5 refactor | `safety_bms_integration.rs` (+module doc 9 scenarios, +converge_to helper, scenario 5 closure → `step` + 모듈 helper 호출, +4 신규 tests). clippy 3 `doc_markdown` errors 수정 (``SoC``, ``BatteryStateBlocksMotion`` backtick). workspace 1209 → **1213 tests**, 각 신규 시나리오 10× flake-free, clippy 0 / fmt clean | **Done (2026-04-23 #049)** |
| **D** | 문서 sync — TASK-103 RV-103-06 Resolved, task_registry TASK-103R Done, MS-004 milestone, project_state, my_state, session log | TASK-103.md RV-103-06 Resolved 박스, task_registry + MS-004 Done 전이, project_state + my_state sync, session log Step 3 추가 | **Done (2026-04-23 #049)** |

---

## 검증 기준

- ✅ `cargo test -p probe-tests` — 9 scenarios 전체 pass (54 tests in probe-tests package)
- ✅ `cargo test --workspace` — 1209 → **1213 tests** (+4)
- ✅ 각 신규 시나리오 10× repeat (bash `for` loop over `cargo test`) flake-free — 각 iteration `4 passed; 0 failed`
- ✅ `cargo clippy --workspace --all-targets -- -D warnings` — 0 warnings (Appendix C.8 regression-gate 유지)
- ✅ `cargo fmt --all -- --check` — clean

---

## 리스크 / 주의사항

1. **`converge_to` rename 이 TASK-125 scenario 5 호출지 회귀 유발 가능성** — rename 범위 = scenario 5 `climb` 호출 1곳 + S-6/7 신규. Phase C 커밋 시 scenario 5 회귀 10× 재확인
2. **S-7 의 t3 (2°C hysteresis) assertion 이 TASK-125 `set_thermal_thresholds` 기본값 50/55/60 에 의존** — SafetyMonitor 생성 후 threshold 조정 없이 default 사용. 조정 시 test hard-coded 온도 동기화 필요
3. **S-9 의 safety_thread 10ms tick + `CONVERGE_TIMEOUT=200ms` budget 충분성** — `BatteryStateBlocksMotion` 해제는 1 tick 안에 반영되는 pure function mapping. 기존 4 scenarios baseline 과 동일 budget 으로 안전
4. **Q3 (b) 결정의 ADR 등재 여부** — `ServiceDemand` 우선순위는 `health.rs` 내 `Ord` derive + 3 unit test 로 이미 확정되어 있고 본 TASK 가 이를 **변경하지 않음** — 기존 결정의 assertion 일 뿐 새 결정 아님. ADR 등재 불필요
