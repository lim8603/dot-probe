# Task Registry

> Task 인덱스 및 경량 WBS — 실제 실행 단위를 등록하고 추적한다

---

## 목적

- 현재 진행 중인 Task와 의존 관계를 빠르게 파악한다
- WBS의 기본 인덱스로 사용한다
- 상세 실행 계획이 필요한 Task는 `tasks/TASK-*.md`로 확장한다

---

## 기록 규칙

- registry에는 `TASK-000` 같은 더미 ID를 남기지 않는다.
- 항목이 없을 때는 표에 예시 행을 넣지 않고 `현재 등록 Task 없음`만 남긴다.
- `담당`, `상태`, `의존`은 실제 운영 상태만 기록한다.
- `문서 경로`는 `tasks/TASK-*.md`를 생성한 경우에만 채우고, 경량 운영이면 비워둘 수 있다.

---

## 최소 동기화 규칙

- `task_registry.md`, `tasks/TASK-*.md`, `project_state.md`의 활성 Task 요약은 최소한 `담당`, `상태`, `마지막 갱신일`, `다음 액션`을 같은 의미로 유지한다.
- 상세 실행 맥락, 판단 근거, 작업 로그는 `tasks/TASK-*.md`나 세션 로그에 두고, registry에는 재개에 필요한 핵심만 적는다.
- `project_state.md`에는 현재 활성 또는 다음 세션에 바로 재개할 Task만 요약한다.

---

## Task 목록

| Task ID | 제목 | 관련 Milestone | 관련 Intent | 담당 | 상태 | 의존 | 비고 |
|---------|------|----------------|-------------|------|------|------|------|
| TASK-001 | Cargo workspace + .gitattributes + CI 매트릭스 세팅 | MS-001 | INT-002 | Forge | Done | 없음 | 크로스플랫폼 3-OS 빌드 |
| TASK-002 | proto 정의 (gRPC 서비스 5개) | MS-001 | INT-002 | Forge | Done | TASK-001 | tonic-build codegen |
| TASK-003 | probe-world (IR 4-Layer, Zone, RouteGraph) | MS-001 | INT-002 | Forge | Done | TASK-001 | WASM 대상 크레이트 |
| TASK-004 | probe-event (ProbeEvent enum, EventLog, RunBundle) | MS-001 | INT-002 | Forge | Done | TASK-001 | WASM 대상 크레이트 |
| TASK-005 | probe-clock (SimClock, DeterminismLevel, Seeded RNG) | MS-001 | INT-002 | Forge | Done | TASK-001 | |
| TASK-006 | WASM 빌드 파이프라인 (probe-world, probe-event) | MS-001 | INT-002 | Forge | Done | TASK-003, TASK-004 | wasm-pack + CI |
| TASK-007 | Core 크레이트 단위 테스트 | MS-001 | INT-002 | Forge | Done | TASK-003~005 | 44→102 tests |
| TASK-008 | Core 크레이트 통합 테스트 | MS-001 | INT-002 | Sage | Done | TASK-007 | 18 integration tests |
| TASK-009 | core/probe-adapter (RobotAdapter Port Trait, Capabilities, TaskSpec) | MS-002 | INT-003 | Forge | Done | TASK-003~005 | ADR-001, ADR-002. 21 tests. **현재: `ports/probe-fleet-interface` / `FleetInterfacePort` (ADR-016/DD-002, #061 rename)** |
| TASK-010 | adapters/probe-adapter-sim (Simulation Adapter 구현) | MS-002 | INT-003 | Forge | Done | TASK-009 | 22 tests, tick 기반 가상 로봇. **현재: `plugins/adapters/interfaces/probe-fleet-interface-stub` (#061 rename + #064 이관/flat, ADR-017 de-sim test stub)** |
| TASK-011 | core/probe-robot (위치인식, 경로계획, 모터제어, 안전감지, WI 실행) | MS-002 | INT-003 | Forge | Done | TASK-009 | 66 tests, RobotRuntime Aggregate |
| TASK-012 | adapters/probe-adapter-vda5050 초안 | MS-002 | INT-003 | Forge | Done | TASK-009 | 25 tests, 도메인 타입 + 매핑 레이어. **현재: `plugins/adapters/interfaces/probe-fleet-interface-vda5050` (#061 rename + #064 이관/flat)** |
| TASK-013 | Adapter/Robot 단위 테스트 | MS-002 | INT-003 | Sage | Done | TASK-009~012 | 15 integration tests (3 모듈) |
| TASK-014 | PostgreSQL 스키마 마이그레이션 | MS-003 | INT-001 | Forge | Done (#067) | TASK-001 | data_model.md §2 → sqlx migrations 0001~0014 (14 tables). `servers/solution` 신설. 데이터티어 `deploy/` compose(PG+Influx+Grafana) 선행. 실 PG 적용·검증 완료 |
| TASK-015 | REST API 구현 (기준정보 CRUD) | MS-003 | INT-001 | Forge | Done (#067) | TASK-002, TASK-014 | servers/solution Axum + sqlx 런타임쿼리. 기준정보 6종 CRUD(robot_models/robot_instances/equipments/payloads/payload_instances/layouts) + ApiError(404/409/422) + `serve` 바이너리. 통합테스트 4(실 DB 게이트). users(인증)·WI packs·world_packs·solutions·sw_packages는 각 소유 Task(016/017/018) |
| TASK-016 | 솔루션 라이프사이클 (생성/시작/정지/Promotion Gate) | MS-003 | INT-001 | Forge | Done (#067) | TASK-015 | solutions CRUD + 상태머신(start/stop/environment-profile, BR-SOL-01 Running 삭제금지/02 프로파일 Stopped 한정/03 force 사유필수) + promotion_gates(통과=4체크∨force). LIVE 기동은 최신 게이트 통과 요구. 삭제 시 게이트 트랜잭션 동반 제거. 통합테스트 3. ADR-017 SimulatorControlPort driver는 TASK-129 |
| TASK-017 | OTA API (패키지 업로드, 서명 검증, 배포 실행) | MS-003 | INT-001 | Forge | Done (#068) | TASK-015 | `entities/sw_packages.rs` — multipart 업로드 + **Ed25519 서명검증(BR-SOL-04 실패 즉시 422, 예외없음)** + SHA-256 산출 + 로컬 storage_root 저장 + list/get/delete + `POST /deploy`(파일 재검증=해시+서명+호환성, S-SOL-05 1~3단계). `config.rs` OtaConfig(env OTA_PUBLIC_KEY/OTA_STORAGE_ROOT). 에이전트 rollout(S-SOL-05 4~6)은 MS-008. 단위 4 + 통합 3(실 DB·실 Ed25519). 의존 ed25519-dalek/sha2/hex |
| TASK-018 | World Pack 생성 파이프라인 | MS-003 | INT-001 | Forge | Done (#068) | TASK-003, TASK-015 | `entities/world_packs.rs` — `POST /layouts/{id}/world-packs` 생성 파이프라인: layout 확인(404) → IR 정규화(serde_json 정렬키) → **`probe-world::WorldModel::from_json` 검증**(422) → `WorldPack::compute_hash`(시스템 공용 결정적 해시, 재현성) → world_packs INSERT(201). list/get. **불변(BR-SOL-07)**: 동일내용=동일hash=409, update/delete 없음. probe-world 재사용, 통합 3 |
| TASK-019 | Solution Server E2E 테스트 | MS-003 | INT-001 | Sage | Done (#068) | TASK-015~018 | `tests/e2e.rs` — 교차-엔티티 전체 플로우 1개: layout → World Pack 생성 → robot_model → solution(world_pack_hash 참조, LIVE) → 게이트없이 start 422 → gate 통과 → start Running(Live) → stop → OTA 업로드+deploy → teardown. 슬라이스 테스트가 못 잡는 통합 검증. **MS-003 종결(6/6)** |
| | | | | | | | |
| | **MS-004 — Robot Control Enrichment (Phase 1: 키네마틱스)** | | | | | | |
| TASK-020 | Forward/Inverse Kinematics 전 타입 보강 (순기구학 + 포화 보상) | MS-004 | INT-003 | Forge | Done | TASK-011 | 오도메트리 필수, 최우선 |
| TASK-021 | Mecanum 3축 속도 벡터 (Y축 strafing + 바퀴 위치 기반 omega) | MS-004 | INT-003 | Forge | Done | TASK-020 | |
| TASK-022 | DoubleSteer 좌표 분리 + ICC 곡선 주행 (6종 DriveMethod) | MS-004 | INT-003 | Forge | Done | TASK-020 | gap 최대 |
| TASK-023 | SingleSteer 편심 오프셋 + 조향 PID | MS-004 | INT-003 | Forge | Done | TASK-020 | 실차 정밀도 |
| TASK-024 | probe-math 유틸리티 크레이트 (각도 정규화, 좌표 변환, 교점 계산, IntegrateExact) | MS-004 | INT-003 | Forge | Done | TASK-011 | |
| | **MS-004 — (Phase 2: 모션 제어)** | | | | | | |
| TASK-025 | DriveProfile 시스템 + DriveMethod/DriveCommand 열거형 | MS-004 | INT-003 | Forge | Done | TASK-020 | 주행 모드별 프로필 |
| TASK-026 | 비대칭 가감속 + 도착 감속 (AdjustSpeed, ProportionalDeacceleration) | MS-004 | INT-003 | Forge | Done | TASK-025 | 4사분면 ramp + arrival_speed_limit |
| TASK-027 | 안전 레벨별 속도 제한 (Emergency/Warning/Caution) | MS-004 | INT-003 | Forge | Done | TASK-025 | ISO 3691-4, ADR-005 |
| TASK-027A | S-curve (jerk-limited) 속도 프로필 — 고속 AGV 적재물 안전 | MS-004 | INT-003 | Forge | Done | TASK-025, TASK-027 | 8 km/h 대응, 가가속도 제한 |
| TASK-027B | 조향 케이블 보호 + 3단계 readiness 설정화 | MS-004 | INT-003 | Forge | Done | TASK-011 | max_angle ±98°, 360° 회전 방지 |
| | **MS-004 — (Phase 2.5: 프로세스 아키텍처)** | | | | | | |
| TASK-028 | 프로세스 아키텍처 (ControlThread + SafetyThread + AlgorithmThreads + tokio runtime) | MS-004 | INT-003 | Forge | Done | TASK-011 | probe-runtime 크레이트, 6스레드 + Supervisor, 25 tests |
| TASK-099 | AlgorithmThread → tokio task 전환 확인/리팩터링 | MS-004 | INT-003 | Forge | Planned | TASK-028 | 📌 ADR-006 §2 정합성 검증 (구 TASK-028A) |
| | **MS-004 — (Phase 3: 네비게이션)** 📌 ADR-006 §1.1 참조 | | | | | | |
| TASK-029 | TraversalGrid + Layered Architecture (Static/Dynamic/Inflation) | MS-004 | INT-004 | Forge | Done | TASK-003 | 📌 ADR-006 §1.1, probe-robot/traversal.rs, 19 tests |
| TASK-030 | Cost-Aware A* Path Planner (SmacPlanner2D 스타일) | MS-004 | INT-004 | Forge | Done | TASK-029 | 📌 ADR-007, probe-robot/astar.rs, 26 tests |
| TASK-030A | TraversalGrid 롤링 윈도우 전환 (Local Costmap) | MS-004 | INT-003 | Forge | Done | TASK-029, TASK-030 | 📌 ADR-008, 50m×50m 윈도우, recenter() 추가, 7 tests |
| TASK-031 | 경로 스무딩 (Circular Arc + Iterative Smoothing) | MS-004 | INT-004 | Forge | Done | TASK-024, TASK-030 | SG 필터 탈락, probe-robot/smoother.rs, 16 tests |
| TASK-032 | MPPI Local Planner + Cost Function 시스템 | MS-004 | INT-004 | Forge | Done | TASK-029, TASK-025 | 📌 ADR-010, DWA→MPPI 전환, 10종 Cost Function |
| TASK-033 | Node-Link 그래프 + Node Step 슬라이딩 윈도우 (5-Node) | MS-004 | INT-004 | Forge | Done | TASK-003, TASK-024 | Layout 경로 추종 핵심 |
| | **MS-004 — (Phase 4: 위치 추종)** 📌 ADR-006 §1.2 참조 | | | | | | |
| TASK-034 | 센서 인터페이스 trait (LaserScanner, IMU) — 로컬라이제이션용 최소 인터페이스 | MS-004 | INT-003 | Forge | Done | TASK-009 | 📌 ADR-006 §1.2, 3종 ScanData + ImuCapability + SensorHealth, 24 tests |
| TASK-035 | 반사판 기반 로컬라이제이션 (삼각형 매칭, Motion Compensation) | MS-004 | INT-003 | Forge | Done | TASK-034, TASK-024 | SVD 포즈, HDOP, PoseQuality, 알고리즘 크레이트 분리 |
| TASK-036 | LocalizationFusion 프레임워크 (다중 소스 선택/퓨전 구조) | MS-004 | INT-003 | Forge | Done | TASK-035 | 3정책(BestQuality/Sticky/Selected), SLAM+반사판 퓨전은 MS-012 이후 |
| | **MS-004 — (Phase 5: 시스템 인프라)** 📌 ADR-006 §2, §4 참조 | | | | | | |
| TASK-037 | 알람 시스템 (AlarmGrade 5단계 통합 + Debounce + AlarmManager + ProbeEvent 확장) | MS-004 | INT-003 | Forge | Done | TASK-011 | AlarmGrade 4→5단계(Info삭제, Danger/Critical추가), probe-alarm 크레이트, Debounce<T>, 43 tests |
| TASK-038 | TransformTree (map→odom→base_link 프레임 체인) | MS-004 | INT-003 | Forge | Done | TASK-024 | 3D SE(3), Quaternion, chain lookup, 2D convenience |
| TASK-039 | 필터 크레이트 (ScalarFilter trait + Ewma/Lwma + PoseFilter + 각도 원형 평균) | MS-004 | INT-003 | Forge | Done | TASK-024 | 33 tests, ParticleFilter 는 MS-012 진입 시 논의 |
| TASK-100 | probe-system (OS 모니터링 유틸: 정규화 지표 — CPU utilization/pressure, 메모리/디스크 ratio, uptime, sysinfo 래핑) | MS-004 | INT-003 | Forge | **Done** | 없음 | 📌 ADR-006 §4, MS-008 Agent + Robot Server 공용. 2026-04-22 #047 완료 + 세션 내 재설계. `SystemMonitorPort` trait + `SysinfoBackend` (cfg-gated off wasm, 플랫폼 정규화 수행) + `StubSystemMonitor` + 5 타입 + `SystemError`. **6 files / +~900 LOC / 27 신규 tests** (types 8 + stub 10 + sysinfo 9). workspace 1162 → 1189 tests. clippy 0 warnings 유지. **본질 결정 Q1~Q7**: Q5 producer/consumer 분리 (probe-event 연동 안 함) + Q7 플랫폼 의미 정규화는 probe-system 책임 (Unix: `max(0, load/core-1)`, Windows: `queue/core` → 소비자 단일 임계값). `LoadAverage { one, five, fifteen }` raw 필드 폐기, `cpu.pressure` 정규화 지표로 수렴. I/O saturation 은 sysinfo 0.38 미지원으로 `None` (후속). 상세 `tasks/TASK-100.md` |
| TASK-101 | BmsPort trait (SoC/SoH/전압/전류/셀 온도/보호 플래그 20+, Master/Slave) | MS-004 | INT-003 | Forge | Done | TASK-034 | `probe-device::bms` 모듈, 11 capabilities, 23 protection flags, 58 tests, ADR-013 Amendment 2026-04-18 (2026-04-18 #030) |
| TASK-102 | ContactorPort (Main/Charge contactor 이중화, 전원 릴레이 제어) | MS-004 | INT-003 | Forge | Done | TASK-101 | `probe-device::contactor` 모듈, 11 capabilities, state-based command, 83 tests, Fault trap state 보장 (2026-04-18 #031) |
| TASK-103 | BMS/Contactor → Safety Degrade + Charge/Health Demand Signal (저배터리 감속 + 가속 derate + Interlock + 충전/격리 신호) | MS-004 | INT-003 | Forge | **Done** | TASK-101, TASK-102, TASK-027 | 실제 복귀 오케스트레이션은 TASK-104 (Fleet). 2026-04-18 #032~#037. 산출물: probe-robot 6 신규 모듈 + probe-device BMS amendment + safety_thread 3-monitor 통합 + probe-tests 4 통합 시나리오, 1162 tests. 부수 산출: ADR-005 Amendment #2 (MotionEnvelope 직교 축), TASK-101 Amendment (DCL/CCL + CURRENT_LIMIT_REPORTING), TASK-103R 분리 (RV-103-06), RSK-009/010/011 승격. Review Findings RV-103-01~09 — Resolved 3 (-07/-08/-09) / Deferred 2 trigger 명시 (-03/-04) / Scheduled 4 (-01/-02/-05/-06). Human Review 승인 2026-04-18 #037 |
| TASK-103R | Safety Integration Test Scenarios 확장 (recovery / multi-axis mix / BatteryStateBlocksMotion release / Critical→Emergency 이행) | MS-004 | INT-003 | Sage | **Done (2026-04-23 #049)** | TASK-103, TASK-125 (Done) | TASK-103 RV-103-06 분리 → 해소. `safety_bms_integration.rs` S-6~S-9 4 시나리오 + module-level `converge_to` helper + scenario 5 refactor. Q3 (b) 현 `ServiceDemand` 우선순위 유지 (ChargerNotProgressing > CalibrationInvalid, code 수정 없음). 원 scope (c) thermal ladder 는 TASK-125 Phase D 선점분 유지. **workspace 1209 → 1213 tests** (+4 통합 시나리오). 각 신규 시나리오 10× flake-free. clippy 0 warnings 유지 / fmt clean. Phase A (Essence) → C (코드) → D (docs sync) 단일 세션 완료 |
| TASK-103S | Safety Integration — Brake Binding (E-Stop / AlarmGrade Critical·Emergency → `BrakeState::Engaged` + `BrakeProtectionFlags::{RELEASE_TIMEOUT, ENGAGE_TIMEOUT}` → driver health degrade) | MS-010 | INT-003 | Forge + Sage | Planned | TASK-103 (Done), TASK-089B (Done), TASK-027 (Done), TASK-081 (Planned — DeviceInfo 공통 trait), MS-010 TASK-110 (통합 테스트) | 2026-04-24 #050 등록. TASK-089B 후속 트리거 1 — safety runtime 에서 `BrakePort` 소비 경로 설계. 범위: (a) `control_thread` 또는 신규 `brake_thread` 에서 `BrakePort::set_desired_state` 주기 re-assert, (b) safety.rs `AlarmGrade::Critical/Emergency` → 모든 브레이크 `desired=Engaged`, (c) E-Stop 회로 감지 시 즉시 engage (safety 판정 경유 여부 결정 필요), (d) parking latch on `SocBand::Critical`, (e) `RELEASE_TIMEOUT` / `ENGAGE_TIMEOUT` protection → health degrade + AlarmGrade 승격. **ADR-005 Amendment 수반 가능** (safety decel + brake engage 이중 레이어). 범위 확정은 TASK-089B 선례의 Essence 사이클 (Q1~Q7) 재사용. MS-005 fleet 경계 외 (본 TASK 는 robot-local) |
| | **MS-004 — (Infra/Quality: Workspace Pedantic Drift 전량 정리, clippy 1.94.1)** — 활성 milestone 귀속, 실제 영향 범위는 workspace 전체 | | | | | | |
| TASK-123A | Clippy Drift Cleanup — Phase A (Policy & Convention) | MS-004 | 전 Intent | Forge | **Done** | 없음 | 2026-04-20 #038 완료. `coding_convention.md` Appendix C 확정 + TASK-123 시리즈 등록. Essence Q1~Q7 Human 승인 (Hybrid / No ADR / min scope / mandatory rationale / approx crate / SAFETY comment / include tests) |
| TASK-123B | Clippy Drift Cleanup — Phase B (Workspace Auto-fix Pass) | MS-004 | 전 Intent | Forge | **Done** | TASK-123A | 2026-04-20 세션 #039 완료. `cargo clippy --fix` 일괄 적용, 39 files / +374/-384, warning 537→247 (-290), 1162 tests 유지. 크레이트별 재집계표는 `tasks/TASK-123B.md` 참조. Commits: `c3b3a42` (refactor) + docs sync |
| TASK-123C | Clippy Drift Cleanup — Phase C (probe-device + probe-math) | MS-004 | 전 Intent | Forge | **Done** | TASK-123A, TASK-123B (Done) | 2026-04-20 세션 #040 완료. 13 warnings (device 7 + math 6) → 0. 4 files +63/-5. `#[allow]` 5개소 모두 rationale 주석 부착. **approx 크레이트 도입 연기** — 5건 float_cmp 모두 bit-exact sentinel 로 판명, Appendix C.3 에 따라 `#[allow]` 로 처리. 1162 tests 유지. Insight: `missing_errors_doc` 은 `# Errors` 섹션 추가가 `#[allow]` 보다 항상 우선 |
| TASK-123D | Clippy Drift Cleanup — Phase D (probe-robot) | MS-004 | 전 Intent | Forge | **Done** | TASK-123A, TASK-123B, TASK-123C (Done) | 2026-04-20 세션 #041 완료. 54 → 0 warnings. 10 files +118/-14. float_cmp 37건 전부 bit-exact sentinel → `#[allow]`+RATIONALE, cast_* 11건 SAFETY+`#[allow]`, items_after_statements + missing_errors_doc 실제 fix, naming/too_many_lines/unused_self `#[allow]` with rationale. **approx 크레이트 2차 연기** (Phase E~G 로). 1162 tests 유지 |
| TASK-123E | Clippy Drift Cleanup — Phase E (probe-localization-reflector + probe-perception-traversal-grid) | MS-004 | 전 Intent | Forge | **Done** | TASK-123A, TASK-123B (Done) | 2026-04-20 세션 #043 완료. 실측 43 warnings (localization 18 + perception 25) → 0. **manual_let_else 2건 실제 fix** (let-else 변환, reflector.rs + reflector_matcher.rs), **missing_fields_in_debug** impl-level `#[allow]` (TraversalGrid cells Vec 의도적 생략), cast_* 30건 SAFETY 주석 + `#[allow]`, similar_names 6건 fn-level `#[allow]` + RATIONALE (Procrustes centroid / AABB / weighted sum / 삼각 거리 관례). **approx 3차 연기** — float_cmp 0건 (Phase F/G 로). 1162 tests 유지. workspace 잔여 157 → 114 |
| TASK-123F | Clippy Drift Cleanup — Phase F (probe-navigation-hierarchical-mppi + probe-runtime) | MS-004 | 전 Intent | Forge | **Done** | TASK-123A, TASK-123B (Done) | 2026-04-20 세션 #044 완료. 실측 79 warnings (navigation 34 + runtime 45) → 0. **9 files +162/-19**. **manual_let_else 4건 실제 fix** (node_link 3 + mppi 1), **needless_pass_by_value 20건 thread body fn-level `#[allow]`**, **# Panics/# Errors 섹션 15건 추가**, cast_* 21건 SAFETY + `#[allow]`, similar_names 3건, float_cmp 4건 sentinel `#[allow]`, used_underscore_binding 2건 rename fix. **approx 4차 연기** — Phase F float_cmp 4건 전부 bit-exact sentinel. workspace 잔여 114 → 30. 1162 tests 유지 |
| TASK-123G | Clippy Drift Cleanup — Phase G (probe-tests + 나머지 작은 크레이트) | MS-004 | 전 Intent | Forge | **Done** | TASK-123A, TASK-123B (Done) | 2026-04-22 세션 #045 완료. 실측 30 warnings (tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1) → 0. **10 files +77/-0**. float_cmp 27건 전부 bit-exact sentinel (3 패턴 — literal pass-through / paused snapshot / **determinism**) fn-level `#[allow]` + RATIONALE, too_many_lines 2건 (exhaustive variant enum) fn-level `#[allow]`, cast_precision_loss 1건 (`i+1 as f64`, `i ≤ 5`) fn-level `#[allow]` + SAFETY. **approx 크레이트 5차 연기 (최종)** — 시리즈 누적 74건 중 approx 후보 0건. workspace 잔여 30 → 0. 1162 tests 유지 |
| TASK-123H | Clippy Drift Cleanup — Phase H (Final Verification + CI Gate Strengthening) | MS-004 | 전 Intent | Forge + Sage | **Done** | TASK-123A~G (Done) | 2026-04-22 세션 #045 완료. **시리즈 종결**. (H1) 101건 `#[allow]` 전수 감사 — 3 subagent 병렬 → 14건 실제 조치 (unnecessary allow 1 제거, cast_* SAFETY 9 보강, stub RATIONALE 3 추가, float_cmp 7 agent false positive 확인). **commit `55fa969`** 에서 workspace clippy 0 warnings 확정. (H2) CI `-D warnings` gate 실상 확인 (`.github/workflows/ci.yml:52`, 3-OS matrix), `probe-proto` (tonic-build auto-generated) 예외 명시화, Appendix C.8 Verified pin + C.9 Proto 예외 섹션. 최종: workspace clippy 0 + 1162 tests + fmt clean + release build clean. 시리즈 누적 **537 → 0 warnings**, `#[allow]` 100건 전부 rationale 존재 |
| TASK-124 | probe-system I/O saturation 구현 (Linux `/proc/pressure/io` PSI + Windows PDH `PhysicalDisk`) | MS-004 | INT-003 | Forge | **Done** | TASK-100 (Done) | 2026-04-22 #047 완료. `io_backend.rs` 신규 (~300 LOC). Linux `PsiBackend` (`some avg10` 파서) + Windows `PdhBackend` (`PhysicalDisk(_Total)\% Disk Time`, PdhCloseQuery via Drop) + `Unsupported` (macOS 등). `windows = "0.62"` target-gated dep + workspace `unsafe_code="forbid"` 예외 (probe-system 만 `deny` + FFI 모듈 `#[allow]`, Appendix C.9 선례). probe-system 30 tests (+3 Win, +6 Linux PSI parser cfg-gated). workspace 1189 → 1192 tests. clippy 0 warnings 유지 |
| TASK-126 | Knowledge Base 보류 인사이트 4건 승격 | — | 전 Intent | Forge | **Done (2026-04-25 #055)** | — | 기술적 인사이트 #6 (driver 책임 경계) + 효과적 패턴 #6 (`converge_to` helper) / #7 (types.rs 최소화) / #8 (YAGNI 해제 조건 명시). 세션 #048~#053 보류분 전량 처리 |
| TASK-125 | Thermal Safety Grade 독립 경로 (RSK-009) — SafetyMonitor 가 `battery.max_cell_temp_c` 연속값을 직접 읽어 BMS flag 와 독립된 AlarmGrade bump | MS-004 | INT-003 | Forge + Sage | **Done (2026-04-23 #048)** | TASK-103 (Done) | ADR-005 Amendment #3 수반. Phase A (Essence Q1~Q7 + ADR + TASK 등록) → B (safety.rs `ThermalBand` + 4 field + `set_thermal_thresholds` + `classify_thermal` + `check()` bump, commit `a7c0ea7`) → C (unit 16 tests, `054d586`) → D (probe-tests scenario 5 `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` 10× flake-free, `d111d70`) → E (docs/state sync). **Q6 세션 내 재정의** (Human 지적, `bbc4ce5`): serial 간헐 패킷 손실은 driver 책임 경계 — NaN/Inf 만 Emergency, "데이터 부재" 는 driver 의 last-known-good / `CommunicationLost` / `SensorFault` 로 surface. snapshot.rs 스키마 무변경. 기본 임계값 Warning 50 / Danger 55 / Emergency 60 / Low -10°C, **`set_thermal_thresholds()` API 로 배터리 모델별 UI 설정 가능**. workspace 1192 → **1209 tests** (+17, Phase C 16 unit + Phase D 1 integration). clippy 0 warnings 유지. **RSK-009 Closed**, TASK-103 RV-103-01 Resolved |
| | **🚨 긴급 스프린트 TASK-127A~D (2026-04-25 #057 계획) → #060 전면 취소, TASK-128 산하 흡수** — 5 hexagon 발견 + Hexagonal 변종 룰북 미정으로 전제 무너짐 | | | | | | |
| TASK-127A | Deferred Decision Audit (cowork 전반 deferred/planned 결정 인벤토리화) | MS-004 (Infra/Quality) | 전 Intent | Forge + Sage | **Done (2026-04-25 #058)** | — | 📌 산출물: `.cowork/06_evolution/deferred_decisions_inventory.md` 신규. 6 entries (DD-001~006) 보존. TASK-128 룰북 결정 시 재참고 |
| TASK-127B | Deferred Decision Resolution (인벤토리 기반 일괄 처리) | MS-004 (Infra/Quality) | 전 Intent | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | TASK-127A (Done) | 📌 B0/B1/B4 산출물 보존 (decision_authority_matrix Rule 1+2, TASK-081D stale 정리, slot_common 메모리 갱신). B2/B3/B5 미실행. Cancel 사유: Hexagonal 변종 룰북 (TASK-128) 미정 상태에서 코드 mv/rename 시 새 stale precedent 생성 위험. Human 결정 (DD-002=B1, DD-004=D2) 도 룰북 확정 후 재검토 |
| TASK-127C | Device Crate Architecture Hard Reset (F vs G 최종 + ADR-013 hard rewrite) | MS-010 | INT-003 | Forge + Sage | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | TASK-127A, TASK-127B | 📌 4단 동치 (1 Port = 1 crate) 의 적용 범위 + 예외 (probe-device 12 port) 자체가 룰북 결정 항목 |
| TASK-127D | TASK-086 DeviceFactory (긴급 스프린트 마무리) | MS-010 (Phase 3) | INT-003 | Forge | **Cancelled (2026-04-25 #060)** — TASK-128 산하 흡수 | TASK-127C, TASK-082, TASK-081A/B/C (Done) | 📌 룰북 확정 후 MS-010 Phase 3 재계획 시 본 작업 재정의 |
| | **TASK-128 — Architecture Refactoring (Probe Variant Hexagonal 룰북 정합화)** | | | | | | |
| TASK-128 | Architecture Refactoring (룰북 결정 + ADR-001/004/006/013 hard reset + 코드/디렉토리/명명 정합화) | 전 Milestone (특히 MS-005/MS-010/MS-011 직접) | 전 Intent | Master + Forge + Sage | **Done (2026-06-15 #062, Human Review Pass)** — ADR-016/017 Accepted + 6 ports `ports/` 이주 + plugins 3종(strategies/adapters/devices) + ADR-001/004/006/013 hard reset + FleetInterfacePort rename + 보류 milestone 문서 정합화(#062) 완료. 잔여(per-MS): struct-명 de-sim(TASK-130) 및 servers/simulation 도입 시 마무리 | — | 📌 #060 발견 2건: (1) Adapter/Interface/Port 단어 정의 불일치 + Hexagonal 정통 driving/driven 이 Probe 양방향 도메인 부적합 + Strategy/Adapter Pattern 분류축 혼합. (2) Probe = 5 hexagon (fleet/robot/simulator/agent/host) 비대칭 시스템 (도메인 3 + 외부시뮬 1 + 운영 1). 산출물: 새 ADR (Probe Variant Hexagonal Architecture) + ADR-001/004/006/013 hard reset + 코드/디렉토리/명명 일괄 정렬. 영향 milestone 보류: MS-005, MS-010 Phase 2~3, MS-011, 부분 MS-003 |
| | **MS-004 — (Phase 6: 고급 경로 계획)** | | | | | | |
| TASK-040 | Hybrid A* Planner (Dubins/RS 모션 모델, 비홀로노믹 글로벌 플래너) | MS-004 | INT-004 | Forge | Planned | TASK-029, TASK-030 | 📌 ADR-007, State Lattice에서 변경 |
| TASK-041 | 드라이브 타입별 PathPlanner — 경로 추종 (Diff/Single/Double/Mecanum) | MS-004 | INT-003 | Forge | Planned | TASK-020~023, TASK-031, TASK-033 | |
| | | | | | | | |
| | **MS-005 — Fleet Server MVP** 📌 ADR-006 §1.6, §5 참조 | | | | | | |
| TASK-044 | probe-orchestrator (Mission, Task DAG, Order — fleet 도메인) | MS-005 | INT-004 | Forge | **Done (2026-06-25 #069)** | TASK-003~005, TASK-009 | 📌 ADR-016 R2 (fleet 도메인, 공유 커널 아님 — ADR-015 §8 Amendment 2026-06-25 로 `servers/fleet` 확정). `servers/fleet` 단일 크레이트(`probe-fleet-server`) lib: ids(MissionId/TaskId/OrderId newtype) + task(Task/TaskState 가드 전이 + TaskDag smart constructor: 비순환·dup·ref 검증, Kahn topo·ready_tasks·roots) + mission(Mission/MissionState, is_completable 가드) + order(Order/OrderState/OrderSource/OrderSpec). Rich 도메인(상태머신 전이 메서드 Result, DAG 불변식 강제). `Task::to_task_spec()` → 포트 `TaskSpec` 변환. 도메인 이벤트는 커널 `probe-event::ProbeEvent` 재사용. 26 단위 테스트, clippy 0, fmt clean. 런타임/액터/채널은 TASK-049. TrafficIncident/ResourceLease/EnergySchedule 는 소비자 Task(048/104)로 연기 |
| TASK-045 | Plugin Port Trait 정의 (Scheduler, Planner, Traffic) | MS-005 | INT-004 | Forge | **Done (2026-06-25 #069)** | TASK-044 | `ports/probe-orchestration` 단일 크레이트(R4 YAGNI): SchedulerPort(allocate, Capability 기반 RobotView::can_perform) + PlannerPort(plan→ExecutionPlan/PlanError) + TrafficPort(evaluate→TrafficDecision Grant/Deny/Wait). 경계 식별자 = Uuid(probe-fleet-interface 선례 일치, 서버가 TaskId↔Uuid 변환). Capabilities/CapabilityId 재사용. seam-first 최소 컨텍스트(world/graph는 046~048 참조구현이 확장). object-safe(Box<dyn>) 검증. Optional(Energy→104/LoadBalancer 연기). 구현은 `plugins/strategies/orchestration/{schedulers,routers,traffics}`. 5 단위 테스트, clippy 0, fmt clean |
| TASK-046 | plugins/strategies/orchestration/schedulers (TaskAllocation 참조 구현) | MS-005 | INT-004 | Forge | **Done (2026-06-25 #069)** | TASK-045 | `plugins/strategies/orchestration/probe-scheduler-greedy`(README prefix `probe-scheduler-*`, 구명 probe-plugin-scheduler 대체). `GreedyScheduler` first-fit: task 순회→`can_perform`(Capability 전부+available) 첫 로봇 배정, 로봇당 tick 1개, 결정적(BR-004 입력순서). cost/nearest 는 위치 컨텍스트 확장 후(seam-first 검증됨). orchestration README 정정(단일 ports/probe-orchestration). 5 단위 테스트, clippy 0, fmt clean |
| TASK-047 | plugins/strategies/orchestration/routers (PathPlanning 참조 구현) | MS-005 | INT-004 | Forge | **Done (2026-06-25 #069)** | TASK-045 | `plugins/strategies/orchestration/probe-router-astar`. `AstarRouter` = 얇은 어댑터: `probe-world::RouteGraph::shortest_path`(커널 검증 A*) 재사용 → `PlannerPort::plan` 에서 `PathResult.node_ids`→`ExecutionPlan.waypoints`, `WorldError`→`PlanError`(RouteNodeNotFound→UnknownNode, NoPath→NoRoute) 매핑. A* 재구현 안 함(세계 IR 일관성). graph 생성자 주입(서버가 WorldModel 에서 빌드, TASK-049). 4 단위 테스트, clippy 0, fmt clean |
| TASK-048 | plugins/strategies/orchestration/traffics (TrafficManagement 참조 구현) | MS-005 | INT-004 | Forge | **Done (2026-06-25 #069)** | TASK-045 | `plugins/strategies/orchestration/probe-traffic-basic`. `BasicTrafficManager` 1구역 1로봇: 점유자 재진입=Grant, 빈 구역=Grant+틱내 예약, 타로봇 점유=Wait. **포트 seam 확장**: `TrafficContext`에 `occupancy: Vec<ZoneOccupancy>` 추가(서버가 매 틱 로봇 위치에서 계산, ADR-015 §1) → 플러그인은 (occupancy,requests) 순수함수, lock 상태 미보유. 결정적. Deny 는 정책 위반용(basic 미발행). 6 단위 테스트, clippy 0, fmt clean |
| TASK-049 | Fleet Server 조립 (core + plugins + WebSocket) | MS-005 | INT-004 | Forge | **Done (2026-06-30 #071, Sage Review Pass)** | TASK-044~048 | `servers/fleet` 런타임 코어(수직슬라이스) + async `FleetRuntime`(퍼-로봇 `RobotActor` tokio) + planner/traffic per-hop 자동결선(`with_world`) + WebSocket/gRPC(`serve` 피처, optional protoc) + Fast Path(estop 즉시정지). RSK-011 RobotHealthSnapshot 원자 스왑, ADR-015 Dual-Loop 틱. `/code-review high` 5수정. default 44/serve 46 tests, clippy 0, fmt clean. Master 승인→Done. 4 RPC 타 마일스톤 unimplemented. 리뷰 노트 3건 이월(TASK-134/135). **상세 원문: [state_archive.md](../06_evolution/state_archive.md) task_registry 이관분 / 세션 #069~#071.** |
| TASK-050 | Redis Stream 연동 (실시간 이벤트 팬아웃) | MS-005 | INT-004 | Forge | **Done (2026-06-30 #071, Review Pass)** | TASK-049 | ADR-003 layer 2 MVP=Producer+Live Rewind seam. 포트 `ports/probe-event-stream`(EventStream async-trait, 중립 StreamEvent, MemoryStream) + 어댑터 `probe-event-stream-redis`(XADD `{ms}-*`/XRANGE, 캐시드 MultiplexedConnection) + serve.rs 디커플링 publisher(bounded mpsc→XADD 베스트에포트, 백프레셔 drop) + bin REDIS_URL 게이트 + deploy redis:7. WSL 라이브 라운드트립 실측. port/adapter 3+3, serve 47, clippy 0. `/code-review high` 4수정. 이월: run-scoped key·final-drain·TimescaleDB consumer/File SSOT/WS-from-Redis. **상세 원문: [state_archive.md](../06_evolution/state_archive.md) / 세션 #071.** |
| TASK-104 | ChargerPort + WirelessChargerPort trait + 충전 스케줄링 (Fleet 배정 → 충전 → 복귀) | MS-005 | INT-004 | Forge | **Done (Part A/B/C/D, #072)** | TASK-049, TASK-101 | Part A `ports/probe-charger`(`aa2836f`, ChargerPort state-based + WirelessChargerPort + StubCharger) / B RSK-010 `is_expected_charging_interlock`(`00f1b53`, Closed — grade Emergency 유지+표현 플래그, UI 소비 MS-007) / C RSK-012 `MotionEnvelope.max_regen_accel`+ADR-005 Amendment #4(`9313e94`, Closed — regen cap=정상감속만, 비상=기계식 브레이크) / **D(#072) FleetCore 전용 에너지 정책** — charger 레지스트리+`ChargeAssignment` 상태머신(reserve→dock→charge→SoC목표→release→복귀, nav route/traffic 재사용, 합성태스크 미오염) + 커널 ChargingStarted/Completed + `SimAdapter` battery 보고 버그수정 + sim charge 분기. 예제 20%→100% 실측. clippy 0, 0 failed. 후속: 실드라이버(FINETECH/In2Power)·Releasing 타임아웃·opportunity charging. **상세 원문: [state_archive.md](../06_evolution/state_archive.md) / 세션 #071~#072.** |
| TASK-051 | Fleet Server E2E 테스트 | MS-005 | INT-004 | Sage | **Done (#073, Review Pass)** | TASK-049, TASK-104 | `servers/fleet/tests/e2e.rs` 10종을 양 런타임 검증 — async(FleetRuntime+SimAdapter 실물리) 5: 미션 완주·충전 사이클(20%→≥90%)·미션+충전 동시·zone 경합 2/2·취소 / sync(FleetServer+ScriptedPort 결정) 5: 라이프사이클·취소·저SoC reserve+dock·healthy 미충전·zone 경합 Pause. 설계 사실: sync tick은 advance no-op→상태 주입 방식. Sage Review(/code-review high, 4 finder) CONFIRMED 2 수정. 62 tests(52 lib + 10 e2e), clippy 0, fmt clean. **→ MS-005 MVP 9/9 종결.** **상세 원문: [state_archive.md](../06_evolution/state_archive.md) / 세션 #073.** |
| TASK-134 | 고급 traffic 전략 (priority + 예약 lookahead + head-on 데드락 회피) | MS-005 (post-MVP) | INT-004 | Forge | Planned | TASK-048, TASK-049 | **(d) 한계 후속 #070, 스케줄: TASK-051(MVP E2E) 이후.** BasicTrafficManager 한계: 1존1로봇·입력순 grant·우선순위/예약 없음·같은 코리도 역방향 head-on 데드락(상호 Wait 영구). 계획: 신규 plugin `probe-traffic-reservation`(TrafficPort) — (1) **priority** grant(mission priority/FIFO age/tiebreak), (2) **예약 lookahead**(다음 1 hop이 아닌 N-hop 세그먼트 예약 → 못 빠져나올 코리도 진입 방지), (3) **head-on 데드락 회피**(상호 점유-요청 탐지 → 저우선 로봇 yield/retreat). **결정 필요(Essence)**: priority 소스, 예약 깊이, 데드락 해소 메커니즘(retreat vs world model 의 passing-place), 포트 계약 확장 여부(TrafficContext priority / TrafficDecision `Yield` 변형 → **ADR 후보**). 참조: probe-traffic-basic README "Reservation systems and priority are future strategies", KB 패턴 |
| TASK-135 | 이동 중 재계획 + route progress 추적 (re-plan on block/world change) | MS-005 (post-MVP) | INT-004 | Forge | Planned | TASK-049, TASK-134 | **(d) 한계 후속 #070, 스케줄: TASK-134 이후.** 현 per-hop은 dispatch 시점 1회 plan + tick마다 nearest-node로 progress 추정(이동 중 재계획 없음). 계획: (1) 명시적 per-robot route progress(도착 시 hop index 전진), (2) **re-plan 트리거**(임계 초과 지속 Wait/Deny, zone 폐쇄/cost 변경 등 world 변화) → planner에 차단 zone 회피 대체경로 요청, (3) TASK-134 yield/retreat와 연동(retreat → 재계획). **결정 필요(Essence)**: re-plan 트리거 정책, 대체경로 제약(avoid-set), 이벤트 모델(RouteReplanned). 선택 의존 TASK-040(Hybrid A*) |
| | **MS-006 — Simulation & Replay (Three-Tier)** 📌 ADR-006 §4 참조 | | | | | | |
| TASK-052 | Three-Tier 시뮬레이션 엔진 (SimulationFidelity Low/Medium/High, 로봇별 Fidelity 혼합, Tier 1 이상적 포즈+노이즈, Tier 2 Costmap 주입) | MS-006 | INT-003 | Forge | Planned | TASK-010, TASK-011 | Tier 1/2 구현. Tier 3 slot 정의만 (구현은 MS-013). probe-device-virtual (MS-010 TASK-087) 활용 |
| TASK-053 | Event Log 3계층 파이프라인 (File → Redis → TimescaleDB) | MS-006 | INT-002 | Forge | Planned | TASK-004, TASK-050 | ADR-003 |
| TASK-054 | Replay 엔진 (RunBundle 로드, SimClock 재생) | MS-006 | INT-002 | Forge | Planned | TASK-053 | ADR-004 §3 ES 하이브리드 |
| TASK-055 | Benchmark 비교 (Plugin 조합별 KPI) | MS-006 | INT-002 | Forge | Planned | TASK-054 | |
| TASK-056 | Determinism 검증 테스트 (동일 seed → 동일 결과) | MS-006 | INT-002 | Sage | Planned | TASK-052, TASK-054 | 핵심 검증 |
| TASK-129 | SimulatorControlPort 정의 (Solution↔Simulator 관리 평면) — 솔루션 인스턴스화(로봇 roster·모델·comm·world·fidelity) + start/stop/reset + speed/scenario + sim 상태 보고 | MS-006 | INT-002, INT-004 | Forge | Planned | TASK-052, TASK-087, TASK-016 | 📌 ADR-017. driver=Solution. `ports/` 신설 슬롯, 구현은 `plugins/adapters/`. 로봇 *제어*는 ①FleetInterfacePort 로 별개(Fleet↔로봇). Benchmark(개념 §6.1)가 본 포트를 소비하는지 본 TASK 에서 확정 |
| TASK-130 | probe-adapter-sim → 테스트 stub 정체성 정정 (de-sim) | MS-006 | INT-003 | Forge | **In Progress** | TASK-129 | 📌 ADR-017. **크레이트 rename Done (#061)**: `probe-adapter-sim` → `probe-fleet-interface-stub` (+ vda5050 → `probe-fleet-interface-vda5050`), Cargo desc/lib.rs doc 를 stub 정체성으로, 1432 tests 통과. **잔여**: `SimAdapter`/`SimRobot` struct 명 de-sim (예: `StubAdapter`/`StubRobot`) + 실제 거취(retire vs 유지)는 `servers/simulation`(TASK-052+) 도입 시 재결정. retire 아님 |
| | **MS-007 — Solution Client** 📌 ADR-006 §6 참조 (WebGL 공통, 키오스크/라이브 뷰) | | | | | | |
| TASK-057 | AppShell + 라우팅 + Redux Store 기본 구조 | MS-007 | INT-005 | Lux | Planned | 없음 | Storybook 기반 |
| TASK-058 | 솔루션 관리 뷰 (CRUD 화면, 솔루션 라이프사이클) | MS-007 | INT-005 | Lux | Planned | TASK-057 | ui_spec §3.1 |
| TASK-059 | 레이아웃 편집기 (CAD 임포트, Zone/Route 편집) | MS-007 | INT-005 | Lux | Planned | TASK-057 | ui_spec §4 |
| TASK-060 | 관제 뷰 (실시간 맵, KPI 대시보드, Live Rewind) | MS-007 | INT-005 | Lux | Planned | TASK-057, TASK-049 | ui_spec §3.2, 📌 ADR-006 §6 WebGL 공통 |
| TASK-105 | 키오스크 뷰 (구역별 대형 스크린, 전체화면, 자동 새로고침) | MS-007 | INT-005 | Lux | Planned | TASK-060 | 📌 ADR-006 §6, WebGL 공통 엔진 활용 (구 TASK-060A) |
| TASK-106 | 관제 라이브 뷰 (WebRTC 플레이어 컴포넌트, 온디맨드 영상) | MS-007 | INT-005 | Lux | Planned | TASK-060, TASK-097 | 📌 ADR-006 §6, MS-011 Phase 4 연계 (구 TASK-060B) |
| TASK-061 | 주행 뷰 (로봇 상태, 수동 제어, E-Stop) | MS-007 | INT-005 | Lux | Planned | TASK-057, TASK-049 | ui_spec §3.3, 새 창 전략, 📌 디바이스 상태 LED 오버레이 |
| TASK-062 | 분석 뷰 (Replay, Benchmark, Event Log 검색) | MS-007 | INT-005 | Lux | Planned | TASK-057, TASK-054 | ui_spec §3.4 |
| TASK-063 | WASM 통합 (probe-world, probe-event) | MS-007 | INT-005 | Lux | Planned | TASK-006, TASK-057 | |
| | **MS-008 — Agent, OTA & Host Sim** 📌 ADR-006 §4 참조 (probe-system) | | | | | | |
| TASK-064 | servers/agent (장치 등록, 헬스, OTA 실행) | MS-008 | INT-006 | Forge | Planned | TASK-002, TASK-014, TASK-100 | 📌 ADR-006 — probe-system 활용 |
| TASK-065 | OTA 배포 파이프라인 (Safety Check → Install → Health Check) | MS-008 | INT-006 | Forge | Planned | TASK-017, TASK-064 | |
| TASK-066 | servers/host-sim (Host 시뮬레이션, Order 패턴 생성, HostInterfacePort 사용) | MS-008 | INT-007 | Forge | Planned | TASK-044, TASK-090A | 📌 ADR-006 §1.7, 시뮬레이션 전용 상위 시스템 대역 |
| TASK-067 | Agent/HostSim E2E 테스트 | MS-008 | INT-007 | Sage | Planned | TASK-064~066 | |
| | | | | | | | |
| | **MS-009 — Advanced Kinematics & Locomotion** 📌 ADR-006 §3 참조 (ControlRuntime\<T\> 일반화) | | | | | | |
| | **(Phase 1: Wheeled — QuadSteer / MobED)** | | | | | | |
| TASK-068 | QuadSteer IK/FK — 4륜 독립 조향 + 4륜 독립 구동 | MS-009 | INT-003 | Forge | Planned | TASK-020~023 | DoubleSteer 일반화, Swerve Drive 호환 |
| TASK-069 | WheelVelocities::QuadSteer (4×steering + 4×drive = 8채널) | MS-009 | INT-003 | Forge | Planned | TASK-068 | types.rs 확장 |
| TASK-070 | EccentricLift 기구학 — 편심축 회전 ↔ 높이 변환 | MS-009 | INT-003 | Forge | Planned | TASK-024 | MobED DnL 모듈 핵심 |
| TASK-071 | PostureController — 4축 편심 → (z, pitch, roll) 자세 제어 | MS-009 | INT-003 | Forge | Planned | TASK-070 | QP 솔버 (nalgebra 또는 외부 크레이트) |
| TASK-072 | 가변 휠베이스 + 장애물 극복 시퀀스 | MS-009 | INT-003 | Forge | Planned | TASK-071 | MobED 45~65cm 가변, 연석 20cm |
| | **(Phase 2: Legged — Quadruped)** | | | | | | |
| TASK-073 | Quadruped 보행 모델 — 관절 기구학 (12-DOF 기본) | MS-009 | INT-003 | Forge | Planned | TASK-024 | Spot 스타일 4족, 3관절/다리 |
| TASK-074 | 보행 패턴 생성기 (Gait Generator) — Walk/Trot/Gallop | MS-009 | INT-003 | Forge | Planned | TASK-073 | CPG 또는 FSM 기반 |
| TASK-075 | 지형 적응 발끝 궤적 (Foot Trajectory Planning) | MS-009 | INT-003 | Forge | Planned | TASK-073, TASK-074 | 비정형 지형 대응 |
| TASK-076 | Quadruped 자세 안정화 (Balance Controller) | MS-009 | INT-003 | Forge | Planned | TASK-073 | IMU + 역기구학 기반 |
| | **(Phase 3: Legged — Humanoid)** | | | | | | |
| TASK-077 | Humanoid 상체+하체 관절 기구학 (20+ DOF) | MS-009 | INT-003 | Forge | Planned | TASK-073 | 양팔, 양다리, 허리, 목 |
| TASK-078 | Bipedal 보행 (ZMP / Capture Point 기반) | MS-009 | INT-003 | Forge | Planned | TASK-077 | 이족 보행 안정성 |
| TASK-079 | Manipulation 기구학 (양팔 작업 공간) | MS-009 | INT-003 | Forge | Planned | TASK-077 | Pick & Place, 도어 열기 등 |
| TASK-080 | MS-009 통합 테스트 + FleetInterfacePort 연동 | MS-009 | INT-003 | Sage | Planned | TASK-068~079 | 전 로봇 타입 통합 검증 (구 RobotAdapter → FleetInterfacePort, ADR-016) |
| | | | | | | | |
| | **MS-010 — Device & Attachment Framework (2-Layer)** 📌 ADR-006 §1.2~§1.3, §2~§5, §7 참조 | | | | | | |
| | **(Phase 1: Layer 1 행동 포트 + 인프라)** | | | | | | |
| TASK-081 | DeviceInfo 공통 trait + Connectable lifecycle + VisionPort + IoMapPort (umbrella) | MS-010 | INT-003 | Forge | Planned (Phase-series) | TASK-034 | 📌 ADR-006 §1.2, Scanner/IMU는 TASK-034 완료, BMS는 MS-004 이관. **2026-04-24 #051 Phase-series 분할**: TASK-081A (DeviceInfo supertrait 흡수) / TASK-081B (VisionPort + IoMapPort 신설) 로 분리. (TASK-081D probe-device 크레이트 해체는 **Cancelled** — ADR-016 R4 YAGNI: `ports/probe-device` 단일 크레이트 영구 유지) 081A Done 시점에 `DeviceInfo` 공통 trait 확정 — TASK-082/084/086/087/103S/107/108 등 후속 TASK 의 "TASK-081 선행" 조건은 **TASK-081A Done 으로 충족** (VisionPort/IoMapPort 필요 없는 한) |
| TASK-081A | DeviceInfo supertrait 흡수 (BmsPort / ContactorPort / BrakePort 3종 통합) | MS-010 | INT-003 | Forge | **Done (2026-04-24 #051)** | TASK-101, TASK-102, TASK-089B | Phase-series Phase A (081). 단일 세션 A→B→C. `core/probe-device/src/device_info.rs` 신규 + 3 Port `: DeviceInfo` supertrait bound + 4 Stub `impl DeviceInfo` 분리 + MinimalPort test fixture 갱신. 현 모듈 구조 유지. workspace 1247 → **1255 tests (+8)**, clippy 0 warnings, fmt clean. 호출처 회귀 0 (snapshot 경유 구조 덕분에 touch 범위 `probe-device` 내부로 한정) |
| TASK-081B | VisionPort + IoMapPort 신규 정의 | MS-010 | INT-003 | Forge | **Done (2026-04-24 #053)** | TASK-081A (Done), TASK-081C (Done) | Phase-series Phase B (081). 단일 세션 A→B→C. `vision/{mod,types,port,stub}.rs` + `iomap/{mod,types,port,stub}.rs` 8 신규 + types.rs `Point3D`+`CameraIntrinsics` 승격 + error.rs 3 variants. `VisionFrame` enum (Rgb / RgbDepth / Stereo) + PixelFormat + VisionCapability 5 flags + StubVision. `IoMap` HashMap + IoSignalValue enum (Bool/U16/U32/I32/F32) + IoMapCapability 5 flags + StubIoMap. 5 Port (BMS/Contactor/Brake/Scanner/IMU) → **7 Port `: DeviceInfo` 통일**. workspace 1256 → **1310 tests (+54)**, clippy 0 warnings, fmt clean. 호출처 touch 0 |
| TASK-081C | Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 | MS-010 | INT-003 | Forge | **Done (2026-04-24 #052)** | TASK-081A (Done), TASK-034 (Done) | Phase-series Phase C (081). 단일 세션 A→B→C. `core/probe-device/src/scanner/{mod,types,port,stub}.rs` + `imu/{mod,types,port,stub}.rs` 8 신규 + `types.rs` 754 → 210 lines 축소 (`SensorStatus` / `SensorHealth` / `MountingPosition` 3종만) + `sensor.rs` 1252 lines 삭제. ScannerPort + ImuPort `: DeviceInfo` supertrait 흡수 완성 (5 Port 통일). top-level re-export 유지로 호출처 touch 1줄 (`probe-robot/src/lib.rs:51`). workspace 1255 → **1256 tests (+1 `stub_imu_health_override`)**, clippy 0 warnings, fmt clean |
| TASK-081D | ~~probe-device 크레이트 해체 (슬롯별 core 크레이트 분리)~~ | MS-010 | INT-003 | Forge | **Cancelled (2026-04-25 #055)** | — | ADR-016 R4 YAGNI 확정 (구 ADR-013 Amendment, ADR-013 Superseded by ADR-016) — device 포트는 `ports/probe-device` 단일 크레이트 내 12 모듈로 영구 유지. 분리 실익 없음 (trait 전용 경량 크레이트, monorepo, heavy dep 유입 경로 없음). 슬롯-당-크레이트 분리 시 디렉토리 오염 + 다수 Cargo.toml 유지 비용 대비 이득 없음 |
| TASK-107 | Layer 1: Protective Stop/Power 행동 포트 (ProtectiveStopPort, PowerStatePort) | MS-010 | INT-003 | Forge | **Done (2026-04-25 #055)** | TASK-081A (Done) | 단일 세션 A→B→C. `protective_stop/` + `power_state/` 각 4-파일 8 신규. Telemetry frame 미적용 (행동 요약 포트 — bool/scalar 질의). `SafetyZone` 3 variants (SoftwareProtective/HardwareProtective/Custom — reset 메커니즘 기준). ProtectiveStopCapability 3 flags + PowerStateCapability 3 flags. StubProtectiveStop/None + StubPowerState/None. 9 Port `: DeviceInfo` 통일. workspace 1310 → 1355 tests (+45), clippy 0, fmt clean. Human 리뷰: Warning variant 추가 + Ord 순서 확정 + probe-device 배치 확정 |
| TASK-108 | Layer 1: Operational 행동 포트 (IdentificationPort, IndicatorPort, PositionFeedbackPort) | MS-010 | INT-003 | Forge | **Done (2026-04-25 #055)** | TASK-081A (Done) | 단일 세션. `identification/` + `indicator/` + `position_feedback/` 각 4-파일 12 신규. IndicatorPort = 유일한 출력(command) 포트 (&self + Mutex). EntityId + IdSource + IndicatorMode + PositionFeedbackCapability. ADR-012 Layer 1 5종 전부 완성. **12 Port `: DeviceInfo` 통일**. workspace 1355 → 1397 tests (+42), clippy 0, fmt clean |
| TASK-089B | BrakePort + power-logic 옵션 (Off-브레이크 / On-브레이크 fail-safe semantic) | MS-010 | INT-003 | Forge | **Done (2026-04-24 #050)** | TASK-102 (선례) | `probe-device::brake` 모듈 (4 files + error.rs 수정). 단일 세션 A→B→C 완료. 소비자는 `desired=Engaged/Released` 의미 기반만, power-wiring driver 내부. StubBrake + StubBrakeNone. workspace 1213 → 1247 tests (+34). clippy 0 warnings, fmt clean. 후속: Safety runtime 통합 (E-Stop→Engaged), DeviceInfo supertrait 흡수 (MS-010 TASK-081) |
| TASK-082 | SensorUpdateTask (IoMap 폴링) + DeviceManager (Connectable lifecycle) | MS-010 | INT-003 | Forge | **Done (2026-06-16 #063)** | TASK-081A (Done), TASK-028 (Done) | ADR-006 Amendment 2026-04-25. DeviceDriver trait (read/write cycle) + Connectable (transport lifecycle) + 소유권 B(상태 분리: DeviceTask 단독 소유, SharedState 경유). 착수 #055, 구현+리뷰 #056, Phase D 종결 #063. `device_task.rs` + `device_manager.rs` 신규 + RobotProcess 통합. workspace → 1432 tests (+24, probe-device +3 / probe-runtime +21), clippy 0 |
| TASK-083 | JoystickThread RT 스레드 (10ms 전용) + JoystickPort | MS-010 | INT-003 | Forge | **Done (2026-06-16 #063)** | TASK-081A (Done), TASK-082 (Done), TASK-028 (Done) | 단일 세션 A→B→C→D. `ports/probe-device/src/joystick/` (13번째 포트, 4-파일 slot) + `core/probe-runtime/src/joystick_thread.rs` (전용 std::thread, staleness/deadman fail-safe→NEUTRAL) + RobotProcess `attach_joystick` post-spawn 통합. workspace 1432 → 1455 tests (+23), clippy 0, fmt clean. 후속: TASK-131/132/133 (ADR-018 Teleop Binding) |
| TASK-131 | JoyAxes amendment — 차량 의미축 → 원시 게임패드 축 (left/right stick + triggers) | MS-010 | INT-003 | Forge | **Done (2026-06-16 #063)** | TASK-083 (Done) | ADR-018 ①. `JoystickState` = {left_stick, right_stick, triggers, buttons, deadman, seq}. `button` 표준 인덱스 모듈(SDL/W3C). JoyStick/JoyTriggers sanitize. JoystickThread fail-safe 불변. 전 참조(stub/thread/process) 갱신. clippy 0 |
| TASK-132 | probe-device-gamepad 드라이버 (gilrs — Xbox/PS/Switch 정규화 + deadman=enable 버튼 홀드) | MS-010 | INT-003 | Forge | **Done (2026-06-16 #063)** | TASK-131 (Done) | ADR-018 ②. `plugins/devices/joysticks/probe-device-gamepad`. gilrs 0.11. 순수 매핑(GamepadReader trait, map_button/deadzone/build_state) 테스트 + GamepadDriver(Gilrs는 !Sync → Mutex 래핑). 7 tests. workspace member 추가 |
| | **(Phase 2: Attachment Port Traits + 서브 런타임)** | | | | | | |
| TASK-085 | ControlRuntime\<T\> 일반화 (제네릭 골격 + AttachmentProfile 서브런타임) | MS-010 (Phase 2) | INT-003 | Forge | **Done (2026-06-24 #064)** | TASK-084 (Done), TASK-028 | `control_runtime.rs`(`ControlRuntime<P>` + `RuntimeMode{Idle/Active/Holding/Error/EStop}` fail-safe 골격) + `attachment_runtime.rs`(`AttachmentProfile`/`DirectActuator` seam/`LiftActuator` 레퍼런스/`AttachmentRuntime` + **tokio task** spawn) + RobotProcess `attach_attachment_runtime`. ControlProfile 최소 유지(ADR-014). **mobile 통합·ManipulatorProfile 은 MS-009**. workspace 1496 → 1512 (+16), clippy 0 |
| | **(Phase 3: 설정 기반 조립)** | | | | | | |
| TASK-086 | DeviceFactory + AlgoFactory (ModelConfig.toml → 동적 조립) | MS-010 (Phase 3) | INT-003 | Forge | **Done (2026-06-24 #064)** | TASK-081~085, TASK-087 | `core/probe-runtime/config.rs`(`ModelConfig` serde 스키마 + `from_toml_str`, plugin 무의존, teleop=TeleopBinding 재사용) + `servers/robot/factory.rs`(Algo/Device/Attachment 구체 레지스트리, feature-gate, UnknownKind/FeatureDisabled). 계층: core ⊄ plugins → 구체 와이어링 servers/robot. config 4 + factory 5 tests |
| TASK-087 | 가상 디바이스 (리치 행동, 카테고리별 — 행동 not 물리) | MS-010 (Phase 3) | INT-003 | Forge | **Done (2026-06-24 #064)** | TASK-081/084/085 | **카테고리별 분리**(Human #064): `attachments/probe-attachment-lift-virtual`(VirtualLift 시간적분, Active→Holding) + `bms/probe-device-bms-virtual`(VirtualBattery SoC 드레인, Connectable). 명명 `probe-{slot}-{type}-virtual`. ADR-017 "디바이스 계층만 스왑". 12 tests, clippy 0 |
| TASK-088 | Robot Server 단일 바이너리 조립 (servers/robot + feature flag) | MS-010 (Phase 3) | INT-003 | Forge | **Done (2026-06-24 #064)** | TASK-086, TASK-087 | `servers/robot` `#[tokio::main]`: toml→Factory→`RobotProcess::spawn`→가상 디바이스/리프트 attach→Initialize+LiftUp 데모→shutdown. feature `default=[reflector,virtual]`. #061 thin slice 대체. 실행 검증: Active→Holding. workspace 1512 → 1533 (+21) |
| | **(데이터 기록 + 예지보전)** | | | | | | |
| TASK-089 | RecordingTask (InfluxDB 시계열) + MaintenanceTask (SQLite 예지보전) | MS-010 | INT-003 | Forge | **Done (2026-06-24 #065)** | TASK-082 | DeviceInfo `maintenance()` 확장 + **`ports/probe-recording`**(RecordingSink/MaintenanceStore async-trait + Memory stubs) + RecordingTask/MaintenanceTask(tokio, best-effort 배치) + **실 드라이버** `plugins/adapters/recording/probe-recording-influxdb`(line-protocol+reqwest, mock 서버 테스트) / `plugins/adapters/maintenance/probe-maintenance-sqlite`(rusqlite bundled). clippy 0 |
| TASK-103S | Safety Integration — Brake Binding (E-Stop/Critical·Emergency → Engaged, transition fault → grade escalation) | MS-010 | INT-003 | Forge | **Done (2026-06-24 #065)** | TASK-089B, TASK-107 | `core/probe-runtime/brake_binding.rs`(`BrakeBinding`, one-way override, ENGAGE_TIMEOUT→Critical/기타→Danger 피드포워드) + safety_thread spawn 결선(panic+종료 safe-rest engage) + RobotProcessConfig `with_brake`. Essence: SafetyThread 내부 결선. brake_binding 13 + safety 2 tests |
| TASK-110 | MS-010 통합 테스트 (Device/Attachment/Factory 전체 플로우) | MS-010 | INT-003 | Sage | **Done (2026-06-24 #065)** | TASK-081~089 + 103S | `core/probe-tests/ms010_device_attachment.rs` — VirtualBattery+VirtualLift+Brake+Recording(MemorySink)+Maintenance(**실 SqliteStore**) 1 RobotProcess end-to-end: LiftUp→Holding, brake safe-rest engage, recording 캡처, sqlite 영속. toml→Factory 는 servers/robot(086/088)에서 별도 검증 |
| | | | | | | | |
| | **MS-011 — External Integration Framework** 📌 ADR-006 §1.4~§1.7, §5, §6 참조 | | | | | | |
| | **(Phase 1: 통신 Port — 수신)** | | | | | | |
| TASK-090 | FleetInterfacePort 확장 (양방향 전체) | MS-011 | INT-004 | Forge | Planned | TASK-009 | 📌 ADR-016/ADR-006 §1.4, `ports/probe-fleet-interface`, 프로토콜 독립, Fleet sim-agnostic |
| TASK-090A | HostInterfacePort (Fleet↔상위 시스템 오더 수신/상태 보고) | MS-011 | INT-004 | Forge | Planned | TASK-090 | 📌 ADR-006 §1.7, MES/MCS/WMS 공통 계약 |
| TASK-091 | HmiRemotePort (주행 UI 통신, 현장 엔지니어용) | MS-011 | INT-003 | Forge | Planned | TASK-090 | 📌 ADR-006 §1.4, 관제와 별개 채널 |
| TASK-092 | HmiPanelPort (물리 패널 / 터치 LCD / 더미) + 우선순위 규칙 | MS-011 | INT-003 | Forge | Planned | TASK-091 | 📌 ADR-006 §1.4, E-Stop > HMI > Fleet |
| | **(Phase 2: 서비스 Port + 시설 연동)** | | | | | | |
| TASK-093 | ServicePort 정의 + probe-service-opcua 참조 구현 | MS-011 | INT-001 | Forge | Planned | TASK-090 | 📌 ADR-006 §1.5, OPC UA 노출 |
| TASK-094 | FacilityPort 정의 + probe-facility-door-plc 참조 구현 | MS-011 | INT-004 | Forge | Planned | TASK-044 | 📌 ADR-006 §1.6, Fleet Task DAG 삽입 |
| TASK-095 | 간이 상위 시스템: probe-mcs-builtin-simple + probe-wms-builtin-simple | MS-011 | INT-004 | Forge | Planned | TASK-090A | 📌 ADR-006 §1.7, builtins/, 중소 고객 올인원 |
| | **(Phase 3: 알고리즘 SDK)** | | | | | | |
| TASK-096 | 알고리즘 외부 제공 SDK (4 Tier: Rust / DynLib / WASM / gRPC) | MS-011 | INT-003 | Forge | Planned | TASK-028 | 📌 ADR-006 §1.1 핵심원칙5, SDK + 테스트 하네스, INT-008 연계 |
| | **(Phase 4: 하드웨어 통신 + 영상)** | | | | | | |
| TASK-097 | VideoStreamPort (RTSP + WebRTC 온디맨드) | MS-011 | INT-003 | Forge | Planned | 없음 | 📌 ADR-006 §1.5, DVR 분리, 동시 시청 제한 |
| TASK-112 | CctvPort PTZ 제어 (Pan/Tilt/Zoom, Modbus TCP 서보) | MS-011 | INT-003 | Forge | Planned | TASK-097 | ServoStar 참조, 관제 연동 (구 TASK-097A) |
| TASK-098 | MS-011 통합 테스트 (통신/서비스/시설/영상 전체 플로우) | MS-011 | INT-001~007 | Sage | Planned | TASK-090~098, TASK-111~112 | E2E 검증 |
| | | | | | | | |
| | **MS-012 — Advanced Localization Algorithms** 📌 INT-008 | | | | | | |
| TASK-042 | 2D LIO (라인 피처 + IMU 사전적분 + 비선형 최적화) | MS-012 | INT-008 | Forge | Planned | TASK-034, TASK-039 | Ceres 대체 전략, 최고 난이도 (MS-004에서 이관). ParticleFilter 필요 여부 MS-012 착수 시 논의 |
| TASK-043 | 3D LIO (2D LIO + 3D 포인트 클라우드 확장) | MS-012 | INT-008 | Forge | Planned | TASK-042 | MS-004에서 이관 |
| TASK-113 | FAST-LIO2 Plugin 통합 (ikd-tree, 실시간 포인트 맵) | MS-012 | INT-008 | Forge | Planned | TASK-043 | nav_ref v3.0a §1.3 |
| TASK-114 | Voxel-SLAM Plugin 평가 (완전 SLAM — 루프클로저 + relocalization 내장) | MS-012 | INT-008 | Forge | Planned | TASK-113 | nav_ref v3.0a §1.3 |
| TASK-115 | Relocalization 서비스 (맵 전환 + 퇴화 환경 복구) | MS-012 | INT-008 | Forge | Planned | TASK-113 | Probe 운영 레이어, nav_ref v3.0a §1.5 |
| TASK-116 | MS-012 통합 테스트 | MS-012 | INT-008 | Sage | Planned | TASK-113~115 | 전체 알고리즘 + LocalizationPort 검증 |
| | **MS-013 — Sensor Simulation & Tier 3** 📌 INT-008 | | | | | | |
| TASK-117 | SensorSimPlugin trait 정의 + IdealLiDARSimPlugin | MS-013 | INT-008 | Forge | Planned | TASK-034 | sim_scope §4.4 |
| TASK-118 | 레이캐스팅 엔진 (World Model IR → 이상적 포인트 클라우드) | MS-013 | INT-008 | Forge | Planned | TASK-003, TASK-117 | 물리 레이어 |
| TASK-119 | 데이터 수집 프로토콜 + 학습 파이프라인 구조 | MS-013 | INT-008 | Forge | Planned | TASK-118 | MID-360 기준, sim_scope §5 |
| TASK-120 | LivoxMID360SimPlugin (학습 기반 raydrop/intensity/noise) | MS-013 | INT-008 | Forge | Planned | TASK-118, TASK-119 | 첫 실센서 모델 |
| TASK-121 | MS-013 통합 테스트 (Tier 3 → FAST-LIO2 입력 검증) | MS-013 | INT-008 | Sage | Planned | TASK-120, TASK-113 | MS-012 연계 |

- `담당`: `Human` / `AI` / `Role-*` / `(Role-* 인수자)`
- `상태`: `Planned` / `In Progress` / `Review` / `Done`
- `마지막 갱신일`: `YYYY-MM-DD`
- `다음 액션`: 다음 세션이 바로 이어받을 수 있는 한 줄 지시
- `의존`: 실제 연결된 `TASK-*` 또는 `없음`

---

## 경량 운영 규칙

- 짧은 작업은 이 문서와 세션 로그만으로 관리할 수 있다.
- 장시간 작업, 승인 지점이 많은 작업, 재개 가능성이 높은 작업은 `tasks/TASK-*.md`를 생성한다.
- `deliverable_plan.md`와 `export_spec.md`에서 WBS source로 이 문서를 우선 사용한다.
- `다음 액션`은 다음 세션이 바로 이어받을 수 있는 한 줄 지시로 유지하고, 여러 단계 상세 계획은 상세 Task 문서로 넘긴다.
