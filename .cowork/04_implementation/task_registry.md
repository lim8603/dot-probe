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

---

## 최소 동기화 규칙

- `task_registry.md`, `tasks/TASK-*.md`, `project_state.md`의 활성 Task 요약은 최소한 `담당`, `상태`, `마지막 갱신일`, `다음 액션`을 같은 의미로 유지한다.
- 상세 실행 맥락·판단 근거·작업 로그는 **세션 로그(상세 1차 SSOT)** 와 `tasks/TASK-*.md`에 두고, registry 비고 셀에는 **재개에 필요한 핵심만** 적는다(비대 시 §셀 비대 방지 규칙 R2 적용).
- `project_state.md`에는 현재 활성 또는 다음 세션에 바로 재개할 Task만 요약한다.

---

## Task 목록

> #263 정리: 긴 칸은 핵심만 남겼다(진행 중 = 어디까지 + 다음 액션 + 상세 포인터 · 끝난 것 = 결과 한 줄 + 포인터). 정리 전 원문 = `git show c83b67af:.cowork/04_implementation/task_registry.md`.

| Task ID | 제목 | 관련 Milestone | 관련 Intent | 담당 | 상태 | 의존 | 비고 |
|---------|------|----------------|-------------|------|------|------|------|
| | **MS-001 — Core Framework** | | | | | | |
| TASK-001 | Cargo workspace + .gitattributes + CI 매트릭스 세팅 | MS-001 | INT-002 | Forge | **Done** | 없음 | 크로스플랫폼 3-OS 빌드 |
| TASK-002 | proto 정의 (gRPC 서비스 5개) | MS-001 | INT-002 | Forge | **Done** | TASK-001 | tonic-build codegen |
| TASK-003 | probe-world (IR 4-Layer, Zone, RouteGraph) | MS-001 | INT-002 | Forge | **Done** | TASK-001 | WASM 대상 크레이트 |
| TASK-004 | probe-event (ProbeEvent enum, EventLog, RunBundle) | MS-001 | INT-002 | Forge | **Done** | TASK-001 | WASM 대상 크레이트 |
| TASK-005 | probe-clock (SimClock, DeterminismLevel, Seeded RNG) | MS-001 | INT-002 | Forge | **Done** | TASK-001 |  |
| TASK-006 | WASM 빌드 파이프라인 (probe-world, probe-event) | MS-001 | INT-002 | Forge | **Done** | TASK-003 · TASK-004 | wasm-pack + CI |
| TASK-007 | Core 크레이트 단위 테스트 | MS-001 | INT-002 | Forge | **Done** | TASK-003 · TASK-004 · TASK-005 |  |
| TASK-008 | Core 크레이트 통합 테스트 | MS-001 | INT-002 | Sage | **Done** | TASK-007 |  |
| | **MS-002 — Robot Adapter Layer** | | | | | | |
| TASK-009 | core/probe-adapter (RobotAdapter Port Trait, Capabilities, TaskSpec) | MS-002 | INT-003 | Forge | **Done** | TASK-003 · TASK-004 · TASK-005 | ADR-001 · ADR-002. 현재 이름 = `ports/probe-fleet-interface` / `FleetInterfacePort`(ADR-016 · #061 rename) |
| TASK-010 | adapters/probe-adapter-sim (Simulation Adapter 구현) | MS-002 | INT-003 | Forge | **Done** | TASK-009 | tick 기반 가상 로봇. 현재 = `plugins/adapters/interfaces/probe-fleet-interface-stub`(#061 rename · #064 이관, ADR-017 test stub) |
| TASK-011 | core/probe-robot (위치인식, 경로계획, 모터제어, 안전감지, WI 실행) | MS-002 | INT-003 | Forge | **Done** | TASK-009 | RobotRuntime Aggregate |
| TASK-012 | adapters/probe-adapter-vda5050 초안 | MS-002 | INT-003 | Forge | **Done** | TASK-009 | 도메인 타입 + 매핑 레이어. 현재 = `plugins/adapters/interfaces/probe-fleet-interface-vda5050`(#061 rename · #064 이관) |
| TASK-013 | Adapter/Robot 단위 테스트 | MS-002 | INT-003 | Sage | **Done** | TASK-009 · TASK-010 · TASK-011 · TASK-012 | 통합 테스트 3 모듈 |
| | **MS-003 — Solution Server MVP** | | | | | | |
| TASK-014 | PostgreSQL 스키마 마이그레이션 | MS-003 | INT-001 | Forge | **Done (#067)** | TASK-001 | data_model.md §2 를 sqlx 마이그레이션으로 옮기고 `servers/solution` 신설, 데이터티어 `deploy/` compose(PG + Influx + Grafana) 선행. 상세 = #067 세션 로그 |
| TASK-015 | REST API 구현 (기준정보 CRUD) | MS-003 | INT-001 | Forge | **Done (#067)** | TASK-002 · TASK-014 | servers/solution Axum + sqlx — 기준정보 6종 CRUD + ApiError + `serve` 바이너리. users · WI packs · world_packs · solutions · sw_packages 는 각 소유 Task(016/017/018). 상세 = #067 세션 로그 |
| TASK-016 | 솔루션 라이프사이클 (생성/시작/정지/Promotion Gate) | MS-003 | INT-001 | Forge | **Done (#067)** | TASK-015 | solutions CRUD + 상태머신(BR-SOL-01 – 03) + promotion_gates, LIVE 기동은 최신 게이트 통과 요구. SimulatorControlPort driver(ADR-017)는 TASK-129. 상세 = #067 세션 로그 |
| TASK-017 | OTA API (패키지 업로드, 서명 검증, 배포 실행) | MS-003 | INT-001 | Forge | **Done (#068)** | TASK-015 | `entities/sw_packages.rs` — multipart 업로드 + Ed25519 서명검증(BR-SOL-04 실패 즉시 422) + SHA-256 + `POST /deploy`(S-SOL-05 1 – 3단계). 에이전트 rollout(4 – 6단계)은 MS-008. 상세 = #068 세션 로그 |
| TASK-018 | World Pack 생성 파이프라인 | MS-003 | INT-001 | Forge | **Done (#068)** | TASK-003 · TASK-015 | `POST /layouts/{id}/world-packs` — IR 정규화 → `WorldModel::from_json` 검증 → `WorldPack::compute_hash`(결정적 해시) → INSERT. 불변(BR-SOL-07): 같은 내용 = 409, update/delete 없음. 상세 = #068 세션 로그 |
| TASK-019 | Solution Server E2E 테스트 | MS-003 | INT-001 | Sage | **Done (#068)** | TASK-015 · TASK-016 · TASK-017 · TASK-018 | `tests/e2e.rs` — layout → World Pack → solution → 게이트 → start/stop → OTA deploy 까지 교차 엔티티 전체 플로우 1개. MS-003 종결(6/6). 상세 = #068 세션 로그 |
| TASK-136 | Solution 서버 users + auth (MS-003 갭 클로저) | MS-003 | INT-001 | Forge | **Done (#077)** | TASK-015 | MS-003 에서 빠진 users(인증) 구현 — users CRUD(BR-SOL-05 논리삭제) + HS256 JWT login/refresh/logout/me + 전 라우트 require_auth · user 관리 admin 전용, Sage 리뷰 Pass. 후속(저심각): 토큰 revocation · 자동 refresh. 상세 = #077 세션 로그 |
| TASK-137 | Solution 서버 work_instruction_packs + instruction_steps + 작업지시서 뷰 | MS-003 · MS-007 | INT-001 · INT-005 | Forge + Lux | **Done (#095)** | TASK-015 · TASK-136 | 작업지시서(WI Pack) 서버(Draft→Review→Approved 승인 워크플로 · SHA-256 · BR-SOL-08 계보) + 클라(마스터-디테일 · 리치 스텝 5종), 서버+클라 통합 Sage Pass. required_capabilities · 활용조건은 관제(MS-006)로 이월. 상세 = #077 · #094 · #095 세션 로그 |
| | **MS-004 — Robot Control Enrichment** | | | | | | |
| | **MS-004 · Phase 1 — 키네마틱스** | | | | | | |
| TASK-020 | Forward/Inverse Kinematics 전 타입 보강 (순기구학 + 포화 보상) | MS-004 | INT-003 | Forge | **Done** | TASK-011 | 오도메트리 필수, 최우선 |
| TASK-021 | Mecanum 3축 속도 벡터 (Y축 strafing + 바퀴 위치 기반 omega) | MS-004 | INT-003 | Forge | **Done** | TASK-020 |  |
| TASK-022 | DoubleSteer 좌표 분리 + ICC 곡선 주행 (6종 DriveMethod) | MS-004 | INT-003 | Forge | **Done** | TASK-020 | gap 최대 |
| TASK-023 | SingleSteer 편심 오프셋 + 조향 PID | MS-004 | INT-003 | Forge | **Done** | TASK-020 | 실차 정밀도 |
| TASK-024 | probe-math 유틸리티 크레이트 (각도 정규화, 좌표 변환, 교점 계산, IntegrateExact) | MS-004 | INT-003 | Forge | **Done** | TASK-011 |  |
| | **MS-004 · Phase 2 — 모션 제어** | | | | | | |
| TASK-025 | DriveProfile 시스템 + DriveMethod/DriveCommand 열거형 | MS-004 | INT-003 | Forge | **Done** | TASK-020 | 주행 모드별 프로필 |
| TASK-026 | 비대칭 가감속 + 도착 감속 (AdjustSpeed, ProportionalDeacceleration) | MS-004 | INT-003 | Forge | **Done** | TASK-025 | 4사분면 ramp + arrival_speed_limit |
| TASK-027 | 안전 레벨별 속도 제한 (Emergency/Warning/Caution) | MS-004 | INT-003 | Forge | **Done** | TASK-025 | ISO 3691-4, ADR-005 |
| TASK-027A | S-curve (jerk-limited) 속도 프로필 | MS-004 | INT-003 | Forge | **Done** | TASK-025 · TASK-027 | 고속 AGV 적재물 안전 — 8 km/h 대응, 가가속도 제한 |
| TASK-027B | 조향 케이블 보호 + 3단계 readiness 설정화 | MS-004 | INT-003 | Forge | **Done** | TASK-011 | max_angle ±98°, 360° 회전 방지 |
| | **MS-004 · Phase 2.5 — 프로세스 아키텍처** | | | | | | |
| TASK-028 | 프로세스 아키텍처 (ControlThread + SafetyThread + AlgorithmThreads + tokio) | MS-004 | INT-003 | Forge | **Done** | TASK-011 | probe-runtime 크레이트, 6스레드 + Supervisor |
| TASK-099 | AlgorithmThread → tokio task 전환 확인/리팩터링 | MS-004 | INT-003 | Forge | **Planned** | TASK-028 | ADR-006 §2 정합성 검증(구 TASK-028A) |
| | **MS-004 · Phase 3 — 네비게이션** | | | | | | |
| TASK-029 | TraversalGrid + Layered Architecture (Static/Dynamic/Inflation) | MS-004 | INT-004 | Forge | **Done** | TASK-003 | ADR-006 §1.1, probe-robot/traversal.rs |
| TASK-030 | Cost-Aware A* Path Planner (SmacPlanner2D 스타일) | MS-004 | INT-004 | Forge | **Done** | TASK-029 | ADR-007, probe-robot/astar.rs |
| TASK-030A | TraversalGrid 롤링 윈도우 전환 (Local Costmap) | MS-004 | INT-003 | Forge | **Done** | TASK-029 · TASK-030 | ADR-008, 50m×50m 윈도우, recenter() 추가 |
| TASK-031 | 경로 스무딩 (Circular Arc + Iterative Smoothing) | MS-004 | INT-004 | Forge | **Done** | TASK-024 · TASK-030 | SG 필터 탈락, probe-robot/smoother.rs |
| TASK-032 | MPPI Local Planner + Cost Function 시스템 | MS-004 | INT-004 | Forge | **Done** | TASK-029 · TASK-025 | ADR-010, DWA→MPPI 전환, 10종 Cost Function |
| TASK-033 | Node-Link 그래프 + Node Step 슬라이딩 윈도우 (5-Node) | MS-004 | INT-004 | Forge | **Done** | TASK-003 · TASK-024 | Layout 경로 추종 핵심 |
| | **MS-004 · Phase 4 — 위치 추종** | | | | | | |
| TASK-034 | 센서 인터페이스 trait (LaserScanner, IMU) | MS-004 | INT-003 | Forge | **Done** | TASK-009 | 로컬라이제이션용 최소 인터페이스 — ADR-006 §1.2, 3종 ScanData + ImuCapability + SensorHealth |
| TASK-035 | 반사판 기반 로컬라이제이션 (삼각형 매칭, Motion Compensation) | MS-004 | INT-003 | Forge | **Done** | TASK-034 · TASK-024 | SVD 포즈, HDOP, PoseQuality, 알고리즘 크레이트 분리 |
| TASK-036 | LocalizationFusion 프레임워크 (다중 소스 선택/퓨전 구조) | MS-004 | INT-003 | Forge | **Done** | TASK-035 | 3정책(BestQuality/Sticky/Selected), SLAM+반사판 퓨전은 MS-012 이후 |
| | **MS-004 · Phase 5 — 시스템 인프라** | | | | | | |
| TASK-037 | 알람 시스템 (AlarmGrade 5단계 + Debounce + AlarmManager) | MS-004 | INT-003 | Forge | **Done** | TASK-011 | AlarmGrade 4→5단계(Info 삭제, Danger/Critical 추가), probe-alarm 크레이트, Debounce<T>, ProbeEvent 확장 |
| TASK-038 | TransformTree (map→odom→base_link 프레임 체인) | MS-004 | INT-003 | Forge | **Done** | TASK-024 | 3D SE(3), Quaternion, chain lookup, 2D convenience |
| TASK-039 | 필터 크레이트 (ScalarFilter trait + Ewma/Lwma + PoseFilter + 각도 원형 평균) | MS-004 | INT-003 | Forge | **Done** | TASK-024 | ParticleFilter 는 MS-012 진입 시 논의 |
| TASK-100 | probe-system (OS 모니터링 유틸 · 정규화 지표) | MS-004 | INT-003 | Forge | **Done (#047)** | 없음 | `SystemMonitorPort` + `SysinfoBackend` + `StubSystemMonitor` — 플랫폼 의미 정규화(`cpu.pressure`)는 probe-system 책임, probe-event 연동 없음. MS-008 Agent + Robot Server 공용(ADR-006 §4). I/O saturation 은 후속. 상세 = [tasks/TASK-100.md](tasks/TASK-100.md) |
| TASK-101 | BmsPort trait (SoC/SoH/전압/전류/셀 온도/보호 플래그, Master/Slave) | MS-004 | INT-003 | Forge | **Done (#030)** | TASK-034 | `probe-device::bms` 모듈 — 11 capabilities, 23 protection flags, ADR-013 Amendment. 상세 = #030 세션 로그 |
| TASK-102 | ContactorPort (Main/Charge contactor 이중화, 전원 릴레이 제어) | MS-004 | INT-003 | Forge | **Done (#031)** | TASK-101 | `probe-device::contactor` 모듈 — 11 capabilities, state-based command, Fault trap state 보장. 상세 = #031 세션 로그 |
| TASK-103 | BMS/Contactor → Safety Degrade + Charge/Health Demand Signal | MS-004 | INT-003 | Forge | **Done (#037)** | TASK-101 · TASK-102 · TASK-027 | 저배터리 감속 · 가속 derate · Interlock · 충전/격리 신호 — safety_thread 3-monitor 통합, ADR-005 Amendment #2(MotionEnvelope), TASK-103R 분리. 실제 복귀 오케스트레이션은 TASK-104(Fleet). 상세 = #037 세션 로그 |
| TASK-103R | Safety Integration Test Scenarios 확장 | MS-004 | INT-003 | Sage | **Done (#049)** | TASK-103 · TASK-125 | recovery · multi-axis mix · BatteryStateBlocksMotion release · Critical→Emergency 이행 4 시나리오(S-6 – S-9) 추가로 RV-103-06 해소, `ServiceDemand` 우선순위는 유지. 상세 = #049 세션 로그 |
| | **MS-004 · Infra/Quality — workspace pedantic drift 정리** | | | | | | |
| TASK-123A | Clippy Drift Cleanup Phase A (Policy & Convention) | MS-004 | 전 Intent | Forge | **Done (#038)** | 없음 | `coding_convention.md` Appendix C 확정 + TASK-123 시리즈 등록. 상세 = #038 세션 로그 |
| TASK-123B | Clippy Drift Cleanup Phase B (Workspace Auto-fix Pass) | MS-004 | 전 Intent | Forge | **Done (#039)** | TASK-123A | `cargo clippy --fix` 일괄 적용, warning 537 → 247. 상세 = [tasks/TASK-123B.md](tasks/TASK-123B.md) |
| TASK-123C | Clippy Drift Cleanup Phase C (probe-device + probe-math) | MS-004 | 전 Intent | Forge | **Done (#040)** | TASK-123A · TASK-123B | warning 0 도달, `#[allow]` 마다 rationale 주석. float_cmp 는 bit-exact sentinel 이라 approx 도입 연기. 상세 = #040 세션 로그 |
| TASK-123D | Clippy Drift Cleanup Phase D (probe-robot) | MS-004 | 전 Intent | Forge | **Done (#041)** | TASK-123A · TASK-123B · TASK-123C | warning 0 도달 — float_cmp sentinel 은 `#[allow]` + RATIONALE, cast_* 는 SAFETY 주석, 나머지는 실제 fix. approx 2차 연기. 상세 = #041 세션 로그 |
| TASK-123E | Clippy Drift Cleanup Phase E (probe-localization-reflector + probe-perception-traversal-grid) | MS-004 | 전 Intent | Forge | **Done (#043)** | TASK-123A · TASK-123B | warning 0 도달 — manual_let_else 실제 fix, cast_* · similar_names 는 `#[allow]` + 주석. approx 3차 연기. 상세 = #043 세션 로그 |
| TASK-123F | Clippy Drift Cleanup Phase F (probe-navigation-hierarchical-mppi + probe-runtime) | MS-004 | 전 Intent | Forge | **Done (#044)** | TASK-123A · TASK-123B | warning 0 도달 — manual_let_else 실제 fix, thread body `needless_pass_by_value` 는 `#[allow]`, # Panics/# Errors 섹션 추가. approx 4차 연기. 상세 = #044 세션 로그 |
| TASK-123G | Clippy Drift Cleanup Phase G (probe-tests + 나머지 작은 크레이트) | MS-004 | 전 Intent | Forge | **Done (#045)** | TASK-123A · TASK-123B | workspace 잔여 warning 0 으로 시리즈 종결. float_cmp 는 전부 bit-exact sentinel 이라 approx 크레이트 도입은 최종 연기. 상세 = #045 세션 로그 |
| TASK-123H | Clippy Drift Cleanup Phase H (최종 검증 + CI 게이트 강화) | MS-004 | 전 Intent | Forge + Sage | **Done** | TASK-123A–G | 시리즈 종결 — `#[allow]` 101건 전수 감사 · workspace clippy 0 warnings 확정 · CI `-D warnings` 게이트 실상 확인과 `probe-proto` 예외 명시. 시리즈 누적 537 → 0 warnings. 상세 = #045 세션 로그 |
| TASK-124 | probe-system I/O saturation 구현 (Linux PSI + Windows PDH) | MS-004 | INT-003 | Forge | **Done** | TASK-100 | `io_backend.rs` 신설 — Linux PSI(`some avg10`) · Windows PDH(`PhysicalDisk(_Total)\% Disk Time`) · 그 밖 `Unsupported`. `windows` 는 target-gated, probe-system 만 `unsafe_code` deny + FFI 모듈 예외. 상세 = #047 세션 로그 |
| TASK-126 | Knowledge Base 보류 인사이트 4건 승격 | — | 전 Intent | Forge | **Done (#055)** | — | 기술적 인사이트 #6(driver 책임 경계) + 효과적 패턴 #6 · #7 · #8 승격, #048 – #053 보류분 전량 처리. 상세 = #055 세션 로그 |
| TASK-125 | Thermal Safety Grade 독립 경로 (RSK-009) | MS-004 | INT-003 | Forge + Sage | **Done (#048)** | TASK-103 | SafetyMonitor 가 `battery.max_cell_temp_c` 연속값을 직접 읽어 BMS flag 와 독립으로 AlarmGrade 를 올린다(ADR-005 Amendment #3). NaN/Inf 만 Emergency, 데이터 부재는 driver 책임 · `set_thermal_thresholds()` 로 모델별 임계 설정. RSK-009 Closed. 상세 = #048 세션 로그 |
| | **TASK-127A–D 긴급 스프린트 — 전면 취소(#060), TASK-128 로 흡수** | | | | | | |
| TASK-127A | Deferred Decision Audit (deferred/planned 결정 인벤토리화) | MS-004 | 전 Intent | Forge + Sage | **Done (#058)** | — | 산출물 = `.cowork/06_evolution/deferred_decisions_inventory.md`(DD-001 – DD-006). TASK-128 룰북 결정 때 재참고. 상세 = #058 세션 로그 |
| TASK-127B | Deferred Decision Resolution (인벤토리 기반 일괄 처리) | MS-004 | 전 Intent | Forge | **Cancelled (#060)** — TASK-128 흡수 | TASK-127A | 룰북(TASK-128) 미정 상태의 코드 mv/rename 이 새 stale 선례를 만들 위험이라 취소. B0/B1/B4 산출물은 보존, B2/B3/B5 미실행. 상세 = #060 세션 로그 |
| TASK-127C | Device Crate Architecture Hard Reset (F vs G 최종 + ADR-013 hard rewrite) | MS-010 | INT-003 | Forge + Sage | **Cancelled (#060)** — TASK-128 흡수 | TASK-127A · TASK-127B | 1 Port = 1 crate 의 적용 범위와 예외(probe-device 12 port) 자체가 룰북 결정 항목이라 TASK-128 로 흡수. 상세 = #060 세션 로그 |
| TASK-127D | TASK-086 DeviceFactory (긴급 스프린트 마무리) | MS-010 | INT-003 | Forge | **Cancelled (#060)** — TASK-128 흡수 | TASK-127C · TASK-082 · TASK-081A–C | 룰북 확정 후 MS-010 Phase 3 재계획 때 재정의하기로 하고 TASK-128 로 흡수. 상세 = #060 세션 로그 |
| | **TASK-128 — 아키텍처 리팩터링 (Hexagonal 룰북 정합)** | | | | | | |
| TASK-128 | Architecture Refactoring (룰북 결정 + ADR hard reset + 코드/명명 정합화) | 횡단 | 전 Intent | Master + Forge + Sage | **Done (#062)** — Human Review Pass | — | ADR-016/017 Accepted · 6 ports `ports/` 이주 · plugins 3종(strategies/adapters/devices) · ADR-001/004/006/013 hard reset · FleetInterfacePort rename. 잔여 struct 명 de-sim 은 TASK-130 으로. 상세 = #062 세션 로그 |
| | **MS-004 · Phase 6 — 고급 경로 계획** | | | | | | |
| TASK-040 | Hybrid A* Planner (Dubins/RS 모션 모델, 비홀로노믹 글로벌 플래너) | MS-004 | INT-004 | Forge | **Planned** | TASK-029 · TASK-030 | ADR-007, State Lattice 에서 변경 |
| TASK-041 | 드라이브 타입별 PathPlanner | MS-004 | INT-003 | Forge | **Planned** | TASK-020–023 · TASK-031 · TASK-033 | 범위 = 경로 추종(Diff/Single/Double/Mecanum) |
| | **MS-005 — Fleet Server MVP** | | | | | | |
| TASK-044 | probe-orchestrator (Mission, Task DAG, Order — fleet 도메인) | MS-005 | INT-004 | Forge | **Done (#069)** | TASK-003–005 · TASK-009 | `servers/fleet`(`probe-fleet-server`) lib 에 Mission · Task DAG · Order 도메인(가드 전이 · DAG 불변식)을 세움(ADR-016 R2). 런타임은 TASK-049, TrafficIncident 등은 소비자 Task(048/104)로 연기. 상세 = #069 세션 로그 |
| TASK-045 | Plugin Port Trait 정의 (Scheduler, Planner, Traffic) | MS-005 | INT-004 | Forge | **Done (#069)** | TASK-044 | `ports/probe-orchestration` 단일 크레이트에 SchedulerPort · PlannerPort · TrafficPort 정의(경계 식별자 = Uuid, object-safe). 구현은 `plugins/strategies/orchestration/`. 상세 = #069 세션 로그 |
| TASK-046 | plugins/strategies/orchestration/schedulers (TaskAllocation 참조 구현) | MS-005 | INT-004 | Forge | **Done (#069)** | TASK-045 | `probe-scheduler-greedy` — `GreedyScheduler` first-fit(Capability 전부 + available 인 첫 로봇, 결정적). cost/nearest 는 위치 컨텍스트 확장 후. 상세 = #069 세션 로그 |
| TASK-047 | plugins/strategies/orchestration/routers (PathPlanning 참조 구현) | MS-005 | INT-004 | Forge | **Done (#069)** | TASK-045 | `probe-router-astar` — `AstarRouter` 는 `probe-world::RouteGraph::shortest_path` 를 재사용하는 얇은 어댑터(A* 재구현 안 함). 상세 = #069 세션 로그 |
| TASK-048 | plugins/strategies/orchestration/traffics (TrafficManagement 참조 구현) | MS-005 | INT-004 | Forge | **Done (#069)** | TASK-045 | `probe-traffic-basic` — `BasicTrafficManager` 1구역 1로봇(타 로봇 점유 시 Wait). `TrafficContext` 에 `occupancy` 를 더해 플러그인을 순수 함수로 둠. 상세 = #069 세션 로그 |
| TASK-049 | Fleet Server 조립 (core + plugins + WebSocket) | MS-005 | INT-004 | Forge | **Done (#071)** — Sage Review Pass | TASK-044–048 | `servers/fleet` 런타임 코어 — async `FleetRuntime`(로봇별 `RobotActor`) · planner/traffic per-hop 결선 · WebSocket/gRPC · Fast Path(estop). 리뷰 노트 3건은 TASK-134/135 로 이월. 상세 = [state_archive.md](../06_evolution/state_archive.md) / #071 세션 로그 |
| TASK-050 | Redis Stream 연동 (실시간 이벤트 팬아웃) | MS-005 | INT-004 | Forge | **Done (#071)** — Review Pass | TASK-049 | ADR-003 layer 2 MVP — 포트 `ports/probe-event-stream` + Redis 어댑터(XADD/XRANGE) + 베스트에포트 publisher(`REDIS_URL` 게이트). 이월 = run-scoped key · final-drain · TimescaleDB consumer 등. 상세 = [state_archive.md](../06_evolution/state_archive.md) / #071 세션 로그 |
| TASK-104 | ChargerPort + WirelessChargerPort trait + 충전 스케줄링 | MS-005 | INT-004 | Forge | **Done (#072)** — Part A – D | TASK-049 · TASK-101 | 충전 포트 2종 · RSK-010/RSK-012 Closed · FleetCore 에너지 정책(`ChargeAssignment`: 예약 → 도킹 → 충전 → 복귀). 후속 = 실드라이버 · Releasing 타임아웃 · opportunity charging. 상세 = [state_archive.md](../06_evolution/state_archive.md) / #072 세션 로그 |
| TASK-051 | Fleet Server E2E 테스트 | MS-005 | INT-004 | Sage | **Done (#073)** — Review Pass | TASK-049 · TASK-104 | `servers/fleet/tests/e2e.rs` 10종으로 async · sync 두 런타임 검증(미션 · 충전 · zone 경합 · 취소). MS-005 MVP 9/9 종결. 상세 = [state_archive.md](../06_evolution/state_archive.md) / #073 세션 로그 |
| TASK-134 | 고급 traffic 전략 (priority + 예약 lookahead + head-on 데드락 회피) | MS-005 | INT-004 | Forge | **Planned (#233)** — 보류 | TASK-048 · TASK-049 | basic 한계 후속 — 신규 `probe-traffic-reservation` 으로 priority · N-hop 예약 · head-on 데드락 회피(포트 계약 확장은 ADR 후보). #233 보류: 관제 정책 논의(마일스톤 후보)라 일정에서 자리를 확인한 뒤 다시. 상세 = [tasks/TASK-134_design.md](tasks/TASK-134_design.md) |
| TASK-135 | 이동 중 재계획 + route progress 추적 (re-plan on block/world change) | MS-005 | INT-004 | Forge | **Planned** | TASK-049 · TASK-134 | TASK-134 이후. 지금은 dispatch 때 1회 plan + nearest-node 진행 추정 — 명시적 route progress · re-plan 트리거 · yield/retreat 연동 계획. 결정 필요 = 트리거 정책 · avoid-set · RouteReplanned 이벤트. 상세 = #070 세션 로그 |
| | **MS-006 — Simulation & Replay** | | | | | | |
| TASK-052 | Three-Tier 시뮬레이션 엔진 (SimulationFidelity Low/Medium/High) | MS-006 | INT-003 | Forge | **Planned** | TASK-010 · TASK-011 | 로봇별 Fidelity 혼합 · Tier 1(이상적 포즈 + 노이즈) · Tier 2(Costmap 주입) 구현, Tier 3 은 slot 정의만(구현 MS-013). probe-device-virtual(TASK-087) 활용 |
| TASK-053 | Event Log 이벤트 인덱스 (TimescaleDB · 구 「3계층 파이프라인」) | MS-006 | INT-002 | Forge | **Planned (#290 범위 재기술)** | TASK-004 · TASK-050 | ADR-003. #136 재계획을 MS-006 재정의(#290 · ADR-093)와 함께 실행 — ① Redis 계층 = 종결(ADR-042 라이브 꼬리 전용 · 코드 그 상태) ② File SSOT = 이 Task 밖 → 이월 B29 C6(변조 증거 감사 로그 · 출시 준비) ③ 남은 범위 = TimescaleDB **이벤트** 인덱스(프레임 아님 · 소비자 TASK-062). 근거 = `06_evolution/work_status_snapshot.md` §6.5 |
| TASK-054 | Run Reproduction (RunBundle 재실행 · 구 「Replay 엔진」) | MS-006 | INT-002 | Forge | **Planned** | TASK-053 | ADR-004 §3. 관제 되감기(ADR-042 완료)와 달리 같은 RunBundle → 같은 결과의 시뮬레이션 재실행(#136 개명). 타입만 있고 저장 · 로드 경로 0 — 범위 = 영속화 + `GetRunBundle`/`ListRunBundles` + SimClock 재실행. 상세 = #136 세션 로그 |
| TASK-055 | Benchmark 비교 (Plugin 조합별 KPI) | MS-006 | INT-002 | Forge | **Planned** | TASK-054 |  |
| TASK-056 | Determinism 검증 테스트 (동일 seed → 동일 결과) | MS-006 | INT-002 | Sage | **Cancelled (#290)** — 이월 B6 흡수 | TASK-052 · TASK-054 | #136 실사 — `servers/fleet/tests/determinism.rs`(TASK-139)가 동일 seed 2회 diff=0 을 상시 게이트로 이미 건다. 남은 구멍(async `FleetRuntime` 하네스 · 크로스 프로세스)은 이월 B6 로(MS-006 재정의 · Master #290 「권고대로」) |
| TASK-129 | SimulatorControlPort 정의 (Solution↔Simulator 관리 평면) | MS-006 | INT-002 · INT-004 | Forge | **Planned** | TASK-052 · TASK-087 · TASK-016 | ADR-017. driver = Solution, 포트는 `ports/` · 구현은 `plugins/adapters/`. 범위 = 솔루션 인스턴스화(roster · 모델 · comm · world · fidelity) + start/stop/reset + speed/scenario + 상태 보고. Benchmark 소비 여부는 이 Task 에서 확정 |
| TASK-130 | probe-adapter-sim → 테스트 stub 정체성 정정 (de-sim) | MS-006 | INT-003 | Forge | **Done (#117)** — 거취 재결정만 잔존 | TASK-129 | ADR-017. 크레이트 rename(#061, `probe-fleet-interface-stub`)과 struct 명 de-sim(#117, `StubAdapter` · `StubRobot`) 완료. retire/유지 거취는 `servers/simulation`(TASK-052+) 도입 때 재결정. 상세 = #117 세션 로그 |
| | **MS-007 — Solution Client** | | | | | | |
| TASK-057 | AppShell + 라우팅 + Redux Store 기본 구조 | MS-007 | INT-005 | Lux | **Done (#076)** | 없음 | AppShell · routing · Redux store · API client · auth/RBAC · i18n · Storybook 과 Fleet WS 초기 관제 뷰 기반. 후속 뷰는 TASK-058A – E · 059 – 063 · 105 – 106. 상세 = #076 세션 로그 |
| TASK-058 | 솔루션 관리 뷰 (CRUD 화면, 솔루션 라이프사이클) | MS-007 | INT-005 | Lux | **Decomposed (#078)** | TASK-057 · TASK-136 | ui_spec §3.1. 과대범위라 TASK-058A – E 로 분해, OTA · Order 시뮬 · 작업지시서 · 레이아웃 CRUD 는 범위 밖. 솔루션↔레이아웃 관계는 ADR-020(하이브리드 · 현장당 단일 라이브)으로 재정의, 반영은 TASK-141. 상세 = #078 세션 로그 |
| TASK-058A | 공통 CRUD 프레임 + 기준정보 셸 | MS-007 | INT-005 | Lux | **Done (#087)** — Sage Review Pass | TASK-057 · TASK-136 · TASK-141 | 스키마 우선 계약(utoipa → openapi.json → gen:api) · `/master/*` · 서버 Paged/ETag/If-Match 412 · 클라 useCrudResource 등 공용 프레임 + 3섹션 셸 + 장비 레퍼런스 뷰. 상세 = #087 세션 로그 |
| TASK-058B | 사용자 관리 뷰 | MS-007 | INT-005 | Lux | **Done (#088)** — Sage Review 반영 | TASK-058A | 사용자 뷰 + users:manage 권한 + useCrudEditDialog + Playwright E2E 신설 + 부트스트랩 admin 계정 · 예약명. 상세 = #088 세션 로그 |
| TASK-058C | 장비 / SW 패키지 뷰 | MS-007 | INT-005 | Lux | **Done (#089)** — Sage Review 반영 | TASK-058A | 장비 동적 폼(서버 스키마 SSOT `GET /equipment-types`) + SW 업로드(Ed25519 검증) + 공통 훅 3종. 상세 = #089 세션 로그 |
| TASK-058D | 로봇 모델·인스턴스 / 페이로드 뷰 | MS-007 | INT-005 | Lux | **Done (#090)** | TASK-058A | 로봇 · 페이로드 Pattern B 마스터-디테일(순수 클라) + CrudTable 행 선택 + InstanceRuntimeLink. 이월 = seed_pose 서버 필드 · 레이아웃 공통화. 상세 = #090 세션 로그 |
| TASK-058E | 솔루션 라이프사이클 뷰 | MS-007 | INT-005 | Lux + Forge | **Done (#092)** — Sage Review 반영 | TASK-058A · TASK-058B–D | 서버(승격 축 · 배경당 단일 라이브 · promote 원자 스위칭 · clone · audit) + 클라(J5 탭 · J6 게이트 · J2 계보). 상세 = #092 세션 로그 |
| TASK-141 | design_decisions §1–13 캐노니컬 반영 (ia_map/ui_spec/domain_model) | MS-007 | INT-005 · INT-001 | Master + Lux | **Done (#087)** | ADR-020 · ADR-021 · ADR-022 | ia_map v1.0 신설 · ui_spec v2.0 · domain_model v1.2 · adr_registry 020/021/022 표기, 코드 변경 0. 데이터모델 상세는 OQ-DM-008/009 로 이월. 상세 = #087 세션 로그 |
| TASK-059 | 레이아웃 편집기 (CAD 임포트, Zone/Route 편집) | MS-007 | INT-005 | Lux | **Done (#291)** — 059A · 059B-A · 059B-B tracer · #108 비동기 발행 · PNG · 도달성 | TASK-057 · TASK-138 | OpenLayers 편집기(ADR-023/024) + 배경 임포트(ADR-028) — DXF 업로드 → 레이어 매핑 → 타일 발행 · #108 비동기 발행 · 경로 그래프 강한 연결성 · PNG 래스터. 벽 통과 링크 검출 = TASK-165 S3. 잔여 주인 = PDF B8 · 오브젝트 스토리지 B10 · 발행 자산 고아 회수 B39. 상세 = [tasks/TASK-059.md](tasks/TASK-059.md) |
| TASK-060 | 관제 뷰 (실시간 맵, KPI 대시보드, Live Rewind) | MS-007 | INT-005 | Lux + Forge | **Done (#291)** — Q2 · Q3 처리량 · Q4 · Q5 · 검색(B74) | TASK-057 · TASK-049 | 관제 맵 · 운영현황(#109) · Q2 오더 다이얼로그 · Q3 처리량 KPI · Q4 되감기 · Q5 오버레이 · 툴바 검색(B74 #210). Q1 복수 라이브 = 종결(#291 — 창마다 라이브 하나 · #208 IA-Q6). 잔여 주인 = Q3 평균 임무 소요 카드 B112 · 문 · 엘리베이터 상태색 TASK-216 R2 · WebRTC TASK-106. 상세 = #178 · #291 세션 로그 |
| TASK-105 | 키오스크 뷰 (구역별 대형 스크린, 전체화면, 자동 새로고침) | MS-007 | INT-005 | Lux | **Planned** | TASK-060 | ADR-006 §6 WebGL 공통 엔진 활용(구 TASK-060A) |
| TASK-106 | 관제 라이브 뷰 (WebRTC 플레이어 컴포넌트, 온디맨드 영상) | MS-007 | INT-005 | Lux | **Planned** | TASK-060 · TASK-097 | ADR-006 §6, MS-011 Phase 4 연계(구 TASK-060B) |
| TASK-061 | 주행 뷰 (로봇 상태, 수동 제어, E-Stop) | MS-007 | INT-005 | Lux | **Planned** | TASK-057 · TASK-049 | ui_spec §3.3 — 새 창 전략, 디바이스 상태 LED 오버레이 |
| TASK-062 | 분석 뷰 (Replay, Benchmark, Event Log 검색) | MS-007 | INT-005 | Lux | **Planned** | TASK-057 · TASK-054 | ui_spec §3.4 |
| TASK-063 | WASM 통합 (probe-world, probe-event) | MS-007 | INT-005 | Lux | **Planned** | TASK-006 · TASK-057 |  |
| TASK-122 | 반사판 맵핑 도구 (Initial Mapping + Manual Mapping 워크플로우) | MS-007 | INT-003 | Lux | **Planned** | TASK-035 · TASK-059 | 관제 레이아웃 편집기 연계, 반사판 맵핑을 도구로 제공 |
| | **작업 명령 도메인 정합 백로그 (#083)** | | | | | | |
| TASK-142 | VDA5050 3.0 어댑터 실기능 (factsheet·zones·supportedZones·loads·battery-rich) | MS-006 | INT-003 | Forge | **Planned** | ADR-021 · ADR-002A | #083 AB-1(최우선). 현 `probe-fleet-interface-vda5050` 는 순수 매퍼(factsheet · 전송 · MQTT 없음) — 실어댑터(전송 · 인증 · serve 배선)와 factsheet = 능력 원천을 이 Task 가 든다. #233: 3.0 이상만 · rumqttd 는 고치지 않음 · 보안 예외 없음 · 타사 로봇은 로봇 곁 중계. 상세 = [TASK-200](tasks/TASK-200.md) §6 |
| TASK-143 | Capability 정량 매칭 (Capacity/Attribute) | MS-005 | INT-004 | Forge | **Planned** | ADR-002A · TASK-142 | #083 AB-2. 현 `can_perform` 은 이산 부분집합만 보고 scheduler 가 `Capabilities.parameters`(슬롯 · 무게 · 치수 등)를 소비하지 않는다 — 매칭 2단(`⊆ ∧ 제약만족`) 구현, factsheet(TASK-142) 급전. 상세 = #083 세션 로그 |
| TASK-144 | 크로스맵 미션 디스패치 결선 (ResourceLease{Elevator}·Pose.z/map_id) | MS-005 | INT-002 · INT-004 | Forge | **Planned** | ADR-022 · TASK-141 | #083 AB-3. 단일 플릿이 여러 맵을 드는 배치의 크로스맵 디스패치 — 로봇은 그대로이고 맵만 넘으므로 풀 것은 엘리베이터 자원 예약 하나(#208). 멀티 플릿 핸드오프는 범위 밖, 화면은 「중계임무」 별도 항목. 상세 = #208 세션 로그 |
| TASK-145 | PayloadInstance task-completion 이벤트 갱신 | MS-005 | INT-001 · INT-004 | Forge | **Planned** | 없음 | #083 AB-5(저심각). `payload_instances` 의 usage/location 이 수동 갱신만이라 task-completion 이벤트로 위치 · 계보를 전진. 상세 = #083 세션 로그 |
| TASK-146 | 스텝 모델 그래프 확장 (분기·동기·보상) | MS-005 | INT-004 | Forge | **Planned** | TASK-141 · ADR-021 | #083 AB-6(모델 상세화 후). 선형 TaskDag 를 분기 · 루프 · 보상 · 동기 제어흐름으로 확장, StepKind(고정/지시) · 바인딩 스키마 포함. 상세 = #083 세션 로그 |
| | **CI 정식 수정 (#083)** | | | | | | |
| TASK-147 | CI Client 테스트 정식화 | MS-007 | INT-005 | Lux + Forge | **Done (#084)** | 없음 | vitest storybook 브라우저 프로젝트가 CI 에 chromium 이 없어 실패하던 것을 client job 에 `npx playwright install --with-deps chromium` 스텝을 넣어 해결(풀 커버리지). 상세 = #084 세션 로그 |
| TASK-148 | probe-runtime flaky 테스트 결정론화 | MS-004 | INT-003 | Forge | **Done (#084)** | 없음 | `safety_thread::brake_binding_engages_on_estop` — 벽시계 sleep 대신 `wait_for_ticks` 헬퍼(heartbeat 폴링)로 실제 루프 진행에 동기화해 macOS CI 경합 제거. 상세 = #084 세션 로그 |
| | **MS-008 — Agent, OTA & Host Sim** | | | | | | |
| TASK-064 | servers/agent (브로드캐스트 발견 · 장치 등록, 헬스, OTA 실행) | MS-008 | INT-006 | Forge | **Done (#157)** — ① – ④ 전부 | TASK-002 · TASK-014 · TASK-100 · TASK-159 | 기계 목록의 주인 — agent 가 스스로 알리고 Administrator 승인으로 원장에 든다(ADR-047), 위 · 아래 두 축 gRPC(ADR-048)로 Stage · Install · 롤백 · 업데이트 신호 loopback 관통, ④-d 로 콘솔 SW 업데이트 주문까지. 이월 = 실 3서버 왕복 + mTLS. 상세 = [tasks/TASK-064.md](tasks/TASK-064.md) |
| TASK-065 | OTA 배포 파이프라인 (첫 설치 · Safety Check → Install → Health Check) | MS-008 | INT-006 | Forge | **Done (#291)** — 결속 · `instance_config` · 첫 설치 = 사람 · 설치 전 안전 질의 | TASK-017 · TASK-064 | 첫 설치는 사람이 유일한 판정자(ADR-046) — `sw_instances` 결속 FK · `instance_config` 관통 · `install::admit`(첫 설치는 `HUMAN_AT_SITE` 만) · 설치 전 `QuerySafety`(로봇 답 = TASK-199 S9). 잔여 주인 = 안전해질 때까지 기다리는 설치 TASK-197 A2-w · 무인 재설치 · 오프라인 반입 근거 TASK-150. 상세 = [tasks/TASK-065.md](tasks/TASK-065.md) |
| TASK-066 | servers/order-sim (오더 시뮬레이션, 예약 기반 오더 발행) | MS-008 | INT-007 | Forge | **Done (#159)** — ① – ④ 관측 tracer | TASK-044 · TASK-090A | 4슬라이스 관통 — 서버 관통(ADR-033) · 발행 모드 A/B · 기한 초과 `DeadlineExceeded` · 오더 알람(ADR-050) · 플릿 재시작 관측(epoch). 이월 = 지속 · 재커미션 → TASK-170, 실패 페이로드 위치 → TASK-169, 복수 라이브 → TASK-060/B11. 상세 = #159 세션 로그 |
| TASK-067 | 실3프로세스 실기동 / 오케스트레이션 (+ Agent/HostSim E2E) | MS-005 · MS-008 | INT-002 · INT-006 · INT-007 | Forge (E2E=Sage) | **Done (#174)** | TASK-064–066 · TASK-171 | 3서버 mTLS 왕복 · conduit MQTT 로봇 실배선(ADR-053) · 오케스트레이션 · SyncSimulation 완료, 브로커 ACL 은 결정된 보류(RSK-015), 콘솔 배포 형상 = ADR-059. mid-task 복구는 TASK-170. 상세 = [tasks/TASK-067.md](tasks/TASK-067.md) |
| TASK-149 | SW 패키지 서명 발급 도구 + 키 관리 절차 | MS-008 | INT-006 | Forge | **Done (#291)** — 도구 | TASK-017 | `solution-sign-package`(keygen/sign/public/verify, Ed25519) — 개인키는 파일로만 · 덮어쓰기 거절 · 회전 = `OTA_PUBLIC_KEY` 쉼표 목록. 잔여 주인 = 키 보관 · 교체 운영 절차 문서 B29(〔L〕). 상세 = #144 세션 로그 |
| TASK-151 | CI 액션 Node 20 deprecation 대응 (선제) | MS-007 | INT-005 | Forge | **Done (#092)** | 없음 | `ci.yml` 액션 상향(checkout v7 · cache v6 · setup-node v7), setup-protoc 는 업스트림 수정본이 없어 경고 수용 — node24 릴리즈 시 상향. develop CI 5잡 그린으로 수락 기준 충족. 상세 = #092 세션 로그 |
| TASK-150 | 배포 개방성 설계 | MS-008 | INT-006 | Master + Forge | **Parked (#291)** — 트리거 = 첫 타사 SW 배포 요구(Master) · 〔L〕 첫 출시 준비 중 먼저 | TASK-064 | 우리 SW 의 신뢰 근거 = 빌드 서명 키 하나(ADR-047) · A/B/C 는 타사 SW 몫이라 실제 벤더 요구를 보고 정한다(B · C 는 ADR-047 의 내장 키 하나를 바꾼다). 그 전에 온 타사 패키지 = `solution-sign-package` 로 우리가 서명(사실상 A). 범위 = 설치 매니페스트 규격 + 신뢰 모델 + 무인 재설치 · 오프라인 반입 근거(TASK-065 잔여 #291). 방향 = 타사 SW 수용 지향(매니페스트: 대상 장치 · 의존성 · 엔트리포인트 · 헬스체크 · 롤백). 신뢰 모델 A 인증 서명 / B 벤더 키 레지스트리 / C 신뢰 등급 중 결정 필요 — 서명 검증은 유지, 매니페스트도 서명 대상. 결정 시 ADR + BR-SOL-04 개정. 상세 = #089 세션 로그 |
| | **MS-009 — Advanced Kinematics & Locomotion** | | | | | | |
| | **MS-009 · Phase 1 — Wheeled (QuadSteer / MobED)** | | | | | | |
| TASK-068 | QuadSteer IK/FK | MS-009 | INT-003 | Forge | **Planned** | TASK-020–023 | 4륜 독립 조향 + 4륜 독립 구동. DoubleSteer 일반화, Swerve Drive 호환 |
| TASK-069 | WheelVelocities::QuadSteer (4×steering + 4×drive = 8채널) | MS-009 | INT-003 | Forge | **Planned** | TASK-068 | types.rs 확장 |
| TASK-070 | EccentricLift 기구학 | MS-009 | INT-003 | Forge | **Planned** | TASK-024 | 편심축 회전 ↔ 높이 변환. MobED DnL 모듈 핵심 |
| TASK-071 | PostureController | MS-009 | INT-003 | Forge | **Planned** | TASK-070 | 4축 편심 → (z, pitch, roll) 자세 제어. QP 솔버(nalgebra 또는 외부 크레이트) |
| TASK-072 | 가변 휠베이스 + 장애물 극복 시퀀스 | MS-009 | INT-003 | Forge | **Planned** | TASK-071 | MobED 45–65cm 가변, 연석 20cm |
| | **MS-009 · Phase 2 — Legged (Quadruped)** | | | | | | |
| TASK-073 | Quadruped 보행 모델 | MS-009 | INT-003 | Forge | **Planned** | TASK-024 | 관절 기구학(12-DOF 기본). Spot 스타일 4족, 3관절/다리 |
| TASK-074 | 보행 패턴 생성기 (Gait Generator) | MS-009 | INT-003 | Forge | **Planned** | TASK-073 | Walk/Trot/Gallop. CPG 또는 FSM 기반 |
| TASK-075 | 지형 적응 발끝 궤적 (Foot Trajectory Planning) | MS-009 | INT-003 | Forge | **Planned** | TASK-073 · TASK-074 | 비정형 지형 대응 |
| TASK-076 | Quadruped 자세 안정화 (Balance Controller) | MS-009 | INT-003 | Forge | **Planned** | TASK-073 | IMU + 역기구학 기반 |
| | **MS-009 · Phase 3 — Legged (Humanoid)** | | | | | | |
| TASK-077 | Humanoid 상체+하체 관절 기구학 (20+ DOF) | MS-009 | INT-003 | Forge | **Planned** | TASK-073 | 양팔, 양다리, 허리, 목 |
| TASK-078 | Bipedal 보행 (ZMP / Capture Point 기반) | MS-009 | INT-003 | Forge | **Planned** | TASK-077 | 이족 보행 안정성 |
| TASK-079 | Manipulation 기구학 (양팔 작업 공간) | MS-009 | INT-003 | Forge | **Planned** | TASK-077 | Pick & Place, 도어 열기 등 |
| TASK-080 | MS-009 통합 테스트 + FleetInterfacePort 연동 | MS-009 | INT-003 | Sage | **Planned** | TASK-068–079 | 전 로봇 타입 통합 검증(구 RobotAdapter → FleetInterfacePort, ADR-016) |
| | **MS-010 — Device & Attachment Framework** | | | | | | |
| | **MS-010 · Phase 1 — Layer 1 행동 포트 + 인프라** | | | | | | |
| TASK-081 | DeviceInfo 공통 trait + Connectable lifecycle + VisionPort + IoMapPort (umbrella) | MS-010 | INT-003 | Forge | **Decomposed (#051)** | TASK-034 | 하위 081A · 081B · 081C Done, 081D Cancelled(ADR-016 R4 — `ports/probe-device` 단일 크레이트 유지). 후속 Task 의 「TASK-081 선행」 조건은 TASK-081A Done 으로 충족(VisionPort/IoMapPort 가 필요 없는 한). 상세 = #051 세션 로그 |
| TASK-081A | DeviceInfo supertrait 흡수 (Bms/Contactor/Brake 3종) | MS-010 | INT-003 | Forge | **Done (#051)** | TASK-101 · TASK-102 · TASK-089B | Phase A(081). `device_info.rs` 신설, 3 Port 에 `: DeviceInfo` supertrait bound, Stub 분리 — 호출처 회귀 없음. 상세 = #051 세션 로그 |
| TASK-081B | VisionPort + IoMapPort 신규 정의 | MS-010 | INT-003 | Forge | **Done (#053)** | TASK-081A · TASK-081C | Phase B(081). `vision/` · `iomap/` 모듈 신설(VisionFrame · IoMap · Stub), `Point3D` · `CameraIntrinsics` 승격 — 7 Port `: DeviceInfo` 통일. 상세 = #053 세션 로그 |
| TASK-081C | Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 | MS-010 | INT-003 | Forge | **Done (#052)** | TASK-081A · TASK-034 | Phase C(081). `scanner/` · `imu/` 슬롯 모듈 분리, `types.rs` 는 공통 3종만 남기고 `sensor.rs` 삭제 — ScannerPort · ImuPort 도 `: DeviceInfo` 흡수. 상세 = #052 세션 로그 |
| TASK-081D | probe-device 크레이트 해체 (슬롯별 core 크레이트 분리) | MS-010 | INT-003 | Forge | **Cancelled (#055)** | — | ADR-016 R4 YAGNI — device 포트는 `ports/probe-device` 단일 크레이트 안 모듈로 영구 유지(분리 실익 없음). 상세 = #055 세션 로그 |
| TASK-107 | Layer 1: Protective Stop/Power 행동 포트 | MS-010 | INT-003 | Forge | **Done (#055)** | TASK-081A | ProtectiveStopPort · PowerStatePort 신설(`SafetyZone` 3 variants · Capability · Stub) — 9 Port `: DeviceInfo` 통일. 리뷰로 Warning variant · Ord 순서 · probe-device 배치 확정. 상세 = #055 세션 로그 |
| TASK-108 | Layer 1: Operational 행동 포트 | MS-010 | INT-003 | Forge | **Done (#055)** | TASK-081A | IdentificationPort · IndicatorPort(유일한 출력 포트) · PositionFeedbackPort 신설 — ADR-012 Layer 1 5종 완성, 12 Port `: DeviceInfo` 통일. 상세 = #055 세션 로그 |
| TASK-089B | BrakePort + power-logic 옵션 | MS-010 | INT-003 | Forge | **Done (#050)** | TASK-102 | Off-/On-브레이크 fail-safe semantic. `probe-device::brake` 모듈 — 소비자는 `desired=Engaged/Released` 의미만, 결선은 드라이버 내부. 후속 = Safety runtime 통합 · DeviceInfo 흡수. 상세 = #050 세션 로그 |
| TASK-082 | SensorUpdateTask (IoMap 폴링) + DeviceManager (Connectable lifecycle) | MS-010 | INT-003 | Forge | **Done (#063)** | TASK-081A · TASK-028 | ADR-006 Amendment. DeviceDriver(read/write cycle) + Connectable(transport lifecycle), 상태는 DeviceTask 단독 소유 · SharedState 경유. `device_task.rs` · `device_manager.rs` + RobotProcess 통합. 상세 = #063 세션 로그 |
| TASK-083 | JoystickThread RT 스레드 (10ms 전용) + JoystickPort | MS-010 | INT-003 | Forge | **Done (#063)** | TASK-081A · TASK-082 · TASK-028 | 13번째 포트 `joystick/` + 전용 스레드 `joystick_thread.rs`(staleness/deadman fail-safe → NEUTRAL) + RobotProcess `attach_joystick`. 후속 = TASK-131/132/133(ADR-018). 상세 = #063 세션 로그 |
| TASK-131 | JoyAxes amendment | MS-010 | INT-003 | Forge | **Done (#063)** | TASK-083 | ADR-018 ①. 차량 의미축 → 원시 게임패드 축: `JoystickState` = left/right stick · triggers · buttons · deadman · seq, 표준 버튼 인덱스. fail-safe 불변. 상세 = #063 세션 로그 |
| TASK-132 | probe-device-gamepad 드라이버 (gilrs) | MS-010 | INT-003 | Forge | **Done (#063)** | TASK-131 | ADR-018 ②. `plugins/devices/joysticks/probe-device-gamepad` — Xbox/PS/Switch 정규화, deadman = enable 버튼 홀드, GamepadDriver 는 Mutex 래핑. 상세 = #063 세션 로그 |
| TASK-133 | TeleopBinding | MS-010 | INT-003 | Forge | **Done (#063)** | TASK-131 | ADR-018 ③ + Amendment(2-모드 안전 게이팅). 모델별 입력 바인딩, `TeleopMode` Idle/Drive/Attachment(drive=`L1 && !R1`, attachment=`R1`, 동시 불가) + `TeleopInterlock` veto. 상세 = #063 세션 로그 |
| | **MS-010 · Phase 2 — Attachment 포트 + 서브 런타임** | | | | | | |
| TASK-084 | AttachmentPort + Lift/Conveyor/Gripper/Manipulator 포트 정의 | MS-010 | INT-003 | Forge | **Done (#063)** | TASK-081A | 신규 크레이트 `ports/probe-attachment` — AttachmentPort + 4 포트 + AttachmentState · ControlMode, AttachmentInterlock 으로 ADR-018 인터록 seam 완성. 후속 = 실드라이버 · ControlRuntime(TASK-085). 상세 = #063 세션 로그 |
| TASK-109 | ValveControllerPort (유압 비례 밸브, CAN 기반 SetPoint/압력 제어) | MS-010 | INT-003 | Forge | **Done (#063)** | TASK-084 | `probe-attachment/src/valve.rs` — SetPoint + 전류/압력 피드백 · Capability · Stub. Layer 2(어태치먼트 내부 액추에이터). 실드라이버는 후속. 상세 = #063 세션 로그 |
| TASK-085 | ControlRuntime\<T\> 일반화 | MS-010 | INT-003 | Forge | **Done (#064)** | TASK-084 · TASK-028 | 제네릭 골격 `ControlRuntime<P>`(fail-safe RuntimeMode) + `AttachmentRuntime` 서브런타임(tokio task) + RobotProcess 결선. mobile 통합 · ManipulatorProfile 은 MS-009. 상세 = #064 세션 로그 |
| | **MS-010 · Phase 3 — 설정 기반 조립** | | | | | | |
| TASK-086 | DeviceFactory + AlgoFactory (ModelConfig.toml → 동적 조립) | MS-010 | INT-003 | Forge | **Done (#064)** | TASK-081–085 · TASK-087 | `ModelConfig` serde 스키마(core, plugin 무의존) + `servers/robot/factory.rs` 구체 레지스트리(feature-gate) — 구체 와이어링은 servers/robot 에. 상세 = #064 세션 로그 |
| TASK-087 | 가상 디바이스 (리치 행동, 카테고리별) | MS-010 | INT-003 | Forge | **Done (#064)** | TASK-081 · TASK-084 · TASK-085 | 행동 not 물리, 카테고리별 분리 — VirtualLift(Active→Holding) · VirtualBattery(SoC 드레인), 명명 `probe-{slot}-{type}-virtual`. ADR-017. 상세 = #064 세션 로그 |
| TASK-088 | Robot Server 단일 바이너리 조립 (servers/robot + feature flag) | MS-010 | INT-003 | Forge | **Done (#064)** | TASK-086 · TASK-087 | `servers/robot` 단일 바이너리: toml → Factory → `RobotProcess::spawn` → 가상 디바이스 attach → 데모 → shutdown, 실행 검증 Active→Holding. 상세 = #064 세션 로그 |
| | **MS-010 · 데이터 기록 + 예지보전** | | | | | | |
| TASK-089 | RecordingTask (InfluxDB 시계열) + MaintenanceTask (SQLite 예지보전) | MS-010 | INT-003 | Forge | **Done (#065)** | TASK-082 | `ports/probe-recording`(RecordingSink · MaintenanceStore) + 두 태스크 + 실 드라이버 InfluxDB(line-protocol) · SQLite(rusqlite). DeviceInfo `maintenance()` 확장. 상세 = #065 세션 로그 |
| TASK-103S | Safety Integration (Brake Binding) | MS-010 | INT-003 | Forge | **Done (#065)** | TASK-089B · TASK-107 | E-Stop/Critical · Emergency → Engaged. `brake_binding.rs`(one-way override, 전이 실패 → 등급 상향) + safety_thread 결선(panic · 종료 시 safe-rest engage). 상세 = #065 세션 로그 |
| TASK-110 | MS-010 통합 테스트 (Device/Attachment/Factory 전체 플로우) | MS-010 | INT-003 | Sage | **Done (#065)** | TASK-081–089 · TASK-103S | `ms010_device_attachment.rs` — 가상 배터리 · 리프트 · 브레이크 · 기록 · 실 SQLite 를 한 RobotProcess 로 end-to-end 검증. toml → Factory 는 servers/robot 에서 별도 검증. 상세 = #065 세션 로그 |
| | **MS-011 — External Integration Framework** | | | | | | |
| | **MS-011 · Phase 1 — 통신 포트 (수신)** | | | | | | |
| TASK-090 | FleetInterfacePort 확장 (양방향 전체) | MS-011 | INT-004 | Forge | **Planned** | TASK-009 | ADR-016/ADR-006 §1.4, `ports/probe-fleet-interface`, 프로토콜 독립, Fleet sim-agnostic |
| TASK-090A | HostInterfacePort (Fleet↔상위 시스템 오더 수신/상태 보고) | MS-011 | INT-004 | Forge | **Planned** | TASK-090 | ADR-006 §1.7, MES/MCS/WMS 공통 계약 |
| TASK-091 | HmiRemotePort (주행 UI 통신, 현장 엔지니어용) | MS-011 | INT-003 | Forge | **Planned** | TASK-090 | ADR-006 §1.4, 관제와 별개 채널 |
| TASK-092 | HmiPanelPort (물리 패널 / 터치 LCD / 더미) + 우선순위 규칙 | MS-011 | INT-003 | Forge | **Planned** | TASK-091 | ADR-006 §1.4, 우선순위 E-Stop > HMI > Fleet · #288: 리셋 버튼 · 모드 키는 장치 계약 `SystemPanelPort` · `OperatingSwitchPort`(ADR-090 D6-1)를 읽는다 — 다시 정의하지 않음 |
| | **MS-011 · Phase 2 — 서비스 포트 + 시설 연동** | | | | | | |
| TASK-093 | ServicePort 정의 + probe-service-opcua 참조 구현 | MS-011 | INT-001 | Forge | **Planned** | TASK-090 | ADR-006 §1.5, OPC UA 노출 |
| TASK-094 | FacilityPort 정의 + probe-facility-door-plc 참조 구현 | MS-011 | INT-004 | Forge | **Planned** | TASK-044 | ADR-006 §1.6, Fleet Task DAG 삽입 |
| TASK-095 | 간이 상위 시스템: probe-mcs-builtin-simple + probe-wms-builtin-simple | MS-011 | INT-004 | Forge | **Planned** | TASK-090A | ADR-006 §1.7, builtins/, 중소 고객 올인원 |
| | **MS-011 · Phase 3 — 알고리즘 SDK** | | | | | | |
| TASK-096 | 알고리즘 외부 제공 SDK (4 Tier: Rust / DynLib / WASM / gRPC) | MS-011 | INT-003 | Forge | **Planned** | TASK-028 | ADR-006 §1.1 핵심원칙5, SDK + 테스트 하네스, INT-008 연계 |
| | **MS-011 · Phase 4 — 하드웨어 통신 + 영상** | | | | | | |
| TASK-111 | MotorControlUnitPort (MCU CANOpen 다채널) | MS-011 | INT-003 | Forge | **Planned** | TASK-090 | target RPM/position, measured current/voltage, brake, 에러코드. Hilscher/RoboteQ/Curtis 등 9벤더(구 TASK-096A) |
| TASK-097 | VideoStreamPort (RTSP + WebRTC 온디맨드) | MS-011 | INT-003 | Forge | **Planned** | 없음 | ADR-006 §1.5, DVR 분리, 동시 시청 제한 |
| TASK-112 | CctvPort PTZ 제어 (Pan/Tilt/Zoom, Modbus TCP 서보) | MS-011 | INT-003 | Forge | **Planned** | TASK-097 | ServoStar 참조, 관제 연동(구 TASK-097A) |
| TASK-098 | MS-011 통합 테스트 (통신/서비스/시설/영상 전체 플로우) | MS-011 | INT-001–007 | Sage | **Planned** | TASK-090–098 · TASK-111–112 | E2E 검증 |
| | **MS-012 — Advanced Localization Algorithms** | | | | | | |
| TASK-042 | 2D LIO (라인 피처 + IMU 사전적분 + 비선형 최적화) | MS-012 | INT-008 | Forge | **Planned** | TASK-034 · TASK-039 | Ceres 대체 전략, 최고 난이도(MS-004에서 이관). ParticleFilter 필요 여부는 MS-012 착수 시 논의 |
| TASK-043 | 3D LIO (2D LIO + 3D 포인트 클라우드 확장) | MS-012 | INT-008 | Forge | **Planned** | TASK-042 | MS-004에서 이관 |
| TASK-113 | FAST-LIO2 Plugin 통합 (ikd-tree, 실시간 포인트 맵) | MS-012 | INT-008 | Forge | **Planned** | TASK-043 | nav_ref v3.0a §1.3 |
| TASK-114 | Voxel-SLAM Plugin 평가 (완전 SLAM — 루프클로저 + relocalization 내장) | MS-012 | INT-008 | Forge | **Planned** | TASK-113 | nav_ref v3.0a §1.3 |
| TASK-115 | Relocalization 서비스 (맵 전환 + 퇴화 환경 복구) | MS-012 | INT-008 | Forge | **Planned** | TASK-113 | Probe 운영 레이어, nav_ref v3.0a §1.5 |
| TASK-116 | MS-012 통합 테스트 | MS-012 | INT-008 | Sage | **Planned** | TASK-113–115 | 전체 알고리즘 + LocalizationPort 검증 |
| TASK-156 | 로봇↔CAD 프레임 정합 (N-점 대응 SE(2) 강체변환) | MS-012 | INT-008 | Forge | **Planned (#106)** | ADR-027 · TASK-036 | ADR-027 이행 — 알고리즘 자기 프레임 → CAD 기준 프레임(ADR-024 Map) 정적 정합: N점 대응 · 폐형 SE(2) 강체변환(스케일 1, Umeyama) · 잔차 RMS 저장. 동적 드리프트 보정 · 3D · 품질 강등 결선은 후속. 상세 = [tasks/TASK-156.md](tasks/TASK-156.md) |
| | **MS-013 — Sensor Simulation & Tier 3** | | | | | | |
| TASK-117 | SensorSimPlugin trait 정의 + IdealLiDARSimPlugin | MS-013 | INT-008 | Forge | **Planned** | TASK-034 | sim_scope §4.4 |
| TASK-118 | 레이캐스팅 엔진 (World Model IR → 이상적 포인트 클라우드) | MS-013 | INT-008 | Forge | **Planned** | TASK-003 · TASK-117 | 물리 레이어 |
| TASK-119 | 데이터 수집 프로토콜 + 학습 파이프라인 구조 | MS-013 | INT-008 | Forge | **Planned** | TASK-118 | MID-360 기준 · sim_scope §5 |
| TASK-120 | LivoxMID360SimPlugin (학습 기반 raydrop/intensity/noise) | MS-013 | INT-008 | Forge | **Planned** | TASK-118 · TASK-119 | 첫 실센서 모델 |
| TASK-121 | MS-013 통합 테스트 (Tier 3 → FAST-LIO2 입력 검증) | MS-013 | INT-008 | Sage | **Planned** | TASK-120 · TASK-113 | MS-012 연계 |
| | **트립와이어 Task (RSK-014 · #079)** | | | | | | |
| TASK-138 | 맵 엔진 비교 스파이크 (OpenLayers vs MapLibre) | MS-007 | INT-005 | Lux | **Done (#098)** | 없음 | RSK-014 ① 해소. 비교 스파이크 실측 결과 OpenLayers 단일 엔진으로 결정(ADR-023) — 비지리 m CRS · 편집 내장이 우세하고 성능은 동등. 스파이크 폐기 · maplibre-gl 제거. 상세 = #098 세션 로그 |
| TASK-139 | 결정론 회귀 테스트 (동일 seed 2회 → Event Log diff=0) | MS-006 | INT-002 | Sage | **Done (#104)** | TASK-049 | `servers/fleet/tests/determinism.rs` — UUID 정규화 후 이벤트 로그 diff=0 을 `cargo test --workspace` 상시 게이트로. 실제 비결정 1건(energy_tick HashMap 순회) 수정 · sans-IO 규율 채택(ADR-026) · RSK-014 ② 해소. 이월 = async 결정론 하네스. 상세 = #104 세션 로그 |
| TASK-140 | clippy unwrap_used/expect_used 게이트 (비테스트 프로덕션 경로) | MS-004 | INT-002 | Forge | **Done (#171)** | 없음 | `unwrap_used` · `expect_used` deny 게이트 성립 — RSK-014 ③ 해소(3/3 Closed). 프로덕션 경로 93건 중 25건은 실제 전환, 68건은 `#[expect(..., reason)]` 로 판정(기준 = coding_convention.md §C.5b). 상세 = #171 세션 로그 |
| | **트리거 게이트 (#091)** | | | | | | |
| TASK-152 | ports API 표면 경화 (ADR-019 §4 semver 약속 이행) | MS-011 | INT-003 · INT-004 | Forge | **Done (#291)** — ①–④ | 없음 | ①–④ 완료 — ports 에러 · 도메인 enum `#[non_exhaustive]` · thiserror 전환 · 3포트 update→Result(OQ-DM-002 종결) · subscribe 계약 규범화. 잔여 주인 = ⑤ advance 거취 + async-native ADR B1 · pub struct 생성자 감사 B2. 상세 = #104 세션 로그 |
| TASK-153 | Fleet 실시간 채널 계약화 | MS-007 | INT-005 · INT-004 | Lux + Forge | **Done (#101)** | 없음 | `FleetUpdate` 를 utoipa 계약에 편입(ADR-025 · openapi + 생성 타입 + CI diff 가드 + 런타임 가드 파싱) + `/fleet?robot=` 딥링크 배선. 잔여였던 robot_id ↔ serial 매핑은 #109(B3)에서 해소. 상세 = #101 세션 로그 |
| | **Solution 서버 백로그 스위프 (#093)** | | | | | | |
| TASK-154 | Solution 서버 백로그 스위프 | MS-007 | INT-005 · INT-003 | Forge | **Done (#102)** | 없음 | 기준정보 쓰기 역할 티어(캐노니컬 미러링) · seed_pose · 자기삭제 / 마지막 관리자 가드 · promote 게이트 병렬 · 전이 ETag + If-Match · audit · ip_address · created_by 토큰 유래. ④ 는 #102 enum 계약화로 해소, sw-packages target 허용목록만 이월. 상세 = #101 세션 로그 |
| | **기준정보 잔여 착수 — 조직 (#094)** | | | | | | |
| TASK-155 | 조직(Organization) 기준정보 뷰 | MS-007 | INT-005 | Forge + Lux | **Done (#094)** | 없음 | 조직 기준정보 뷰 풀스택 Pattern A — 라벨 CRUD만(참조 스레딩은 YAGNI). Sage 리뷰 결함 0. 상세 = #094 세션 로그 |
| | **되감기 재생기 전환 (#133)** | | | | | | |
| TASK-157 | 되감기 재생기 전환 | MS-007 | INT-005 | Forge + Lux | **Done (#134)** | ADR-042 | 재생 전에 녹화 전체를 보내던 것을 MCAP 세그먼트 녹화(5분 회전) + 서버 시킹 + 창 스트리밍으로 전환 — 진입 8초 → 114 ms · 전송 351 MB → 278 KB. 라이브 WS 경량화는 독립 이월. 상세 = [tasks/TASK-157.md](tasks/TASK-157.md) |
| | **#135 이후 등재 — 번호 순 (마일스톤은 행마다)** | | | | | | |
| TASK-158 | 시뮬레이션 작업 도메인 — 예약 편집 + `SyncSimulation` | MS-008 | INT-007 | Forge + Lux | **Done (#135)** | ADR-043 | 예약 · 실행 설정을 Solution DB 1급 도메인으로 하고 `SyncSimulation`(order-sim 첫 gRPC 서버)으로 재시작 없이 반영 · 오더 시뮬 뷰 = 편집 표면 · B33 ⓐ 종결 · `FLEET_MAX_LIVE_ORDERS` 승격. 상세 = [tasks/TASK-158.md](tasks/TASK-158.md) |
| TASK-159 | 소프트웨어 3층 도메인 | MS-008 | INT-006 · INT-001 | Forge | **Done (#141)** | ADR-046 | `sw_instances` 테이블 + 조회 뷰 · CRUD + ETag · 조직 직접 소유 · 3층 조회. 기본값 `source='Manual'` · `state='Unknown'`, 유일 제약 `(host_name, release_id)` 는 업그레이드를 막지 않는다. 회수 순서(설치본 → 릴리즈)가 계약. 상세 = #141 세션 로그 |
| TASK-160 | 기준정보 · 소프트웨어 세 영역 화면 (패키지 · 릴리즈 · 인스턴스 + agent 발견) | MS-007 | INT-005 | Lux | **Done (#166)** | TASK-159 | 슬라이스 0·1·2 + B46-A · B46-B 전부 Done, 이월 없음. 인스턴스 영역 = 원격 조작 표면. 남은 후속 후보(`DownloadReleaseRequest.release_id` wire 이름)는 지금 흔들 이유가 없어 닫힘. 상세 = #166 세션 로그 |
| TASK-161 | 주문 출처를 어댑터가 선언한다 (`MES` / `WMS`) | MS-005 | INT-004 | Forge | **Done (#141)** | 없음 | `HostInterfacePort::system()`(기본값 없음)으로 어댑터가 출처를 등록 시 선언 — 인테이크가 상수 대신 `OrderSource::from(host.system())`, 미지 값은 `OrderSimulator`. 어휘를 대문자 wire(`as_wire()`)로 정정. 상세 = #141 세션 로그 |
| TASK-162 | 솔루션 구성 폼 — 조직 필터 + 작업지시서 · 작업양식 선언 | MS-007 | INT-005 · INT-001 | Lux + Forge | **Done (#208)** | TASK-159 | ⓐ 조직이 배경 · 설치본 후보를 폼에서 좁힌다(라벨 없는 행 · 이미 고른 값은 남김) ⓑ 작업지시서 · 작업양식 선언 → 승격 시 핀 — 버전 분기가 제품 경로로 돌고, 초안이 딛은 팩이 삭제되던 구멍도 닫힘. 상세 = #208 세션 로그 |
| TASK-163 | 가상 로봇 화면 | MS-006 | INT-003 · INT-005 | Lux + Forge | **Planned** | TASK-052 | 지금 `PlaceholderView`. 대상 = 솔루션에 배정된 로봇 인스턴스 — 하나씩 속성을 고쳐 그 조건으로 시뮬을 본다. 다음 = 착수 시 저장 위치(기준정보 갱신 vs 솔루션 범위 오버레이) 결정. 상세 = #141 세션 로그 |
| TASK-164 | 가상 환경 화면 — 세계 결함 주입 (B21) | MS-006 | INT-003 · INT-005 | Lux + Forge | **Planned** | TASK-163 | 지금 `PlaceholderView`. 이월 B21 승격 — 설비 「지금 못 씀」 · 링크 막기로 거부 5종을 확률이 아니라 원인으로 만든다. 시뮬레이션 섹션 안에만 둔다(`ia_map.md` §1 안전 경계). 상세 = #141 세션 로그 |
| TASK-165 | 승격 게이트 정직화 | MS-007 | INT-001 · INT-002 | Forge + Lux | **Done (#291)** — S0 – S4 | ADR-075 | 검사 목록 · 현장 규칙 · 시뮬 결선. S0 – S4 Done(카탈로그 23). 잔여 주인 = S5 시뮬 결선 TASK-211 S7 · `evasion_space` · `push_chain_finite` TASK-134 · 135(보류 #233). 상세 = [tasks/TASK-165.md](tasks/TASK-165.md) |
| TASK-166 | 로봇 상태 축 분리 — 운영 모드(물리 키) · 실행 상태 · 이상 | MS-005 | INT-004 | Forge + Lux | **Done (#150)** | 없음 | 한 칸에 접혀 있던 로봇 상태를 모드 · 실행(+ `paused`) · 이상 세 축으로 분리 — 배차 판정 = 자동 ∧ 이상 없음 ∧ 작업 없음 한 줄, `safetyState` 수용. 근거 = [design_decisions_robot_state_axes.md](../03_design_artifacts/design_decisions_robot_state_axes.md) · 상세 = [tasks/TASK-166.md](tasks/TASK-166.md) |
| TASK-167 | 호스트 정체 복구 — 복제 감지 · 재바인딩 · 후보 지문 | MS-008 | INT-006 | Forge + Lux | **Done (#151)** | TASK-064 · B44 | 복제 감지(같은 `agent_id` 다른 주소 → 한 줄로 접고 승인 409) · 재바인딩 API(옮기는 것은 `agent_id` 와 관측 주소뿐) · 후보 지문 `GetHostInfo` + MAC 중심 대조 제안. 잔여(HealthReport 정적 셋 정리) #151 종결 · B44 · B51 회수. 상세 = #151 세션 로그 |
| TASK-168 | 로봇 층 상태 축 분리 (모드 / 실행 / 이상) | MS-005 | INT-004 | Forge | **Done (#151)** | TASK-166 | 로봇 층 상태를 실행 · 모드 · 이상 세 축으로 분리 + `can_dispatch()` 허용 한 줄(사유가 축 이름으로) + teleop ↔ 런타임 모드 결선 결함 수정. 번역표 = `probe-tests::robot_fleet_axes`. 상세 = [tasks/TASK-168.md](tasks/TASK-168.md) · [design_decisions_robot_layer_axes.md](../03_design_artifacts/design_decisions_robot_layer_axes.md) |
| TASK-169 | 운반물 보유 잠금 (판정 · 할당 게이트 · 화면에서 푸는 자리) | MS-005 · MS-007 | INT-003 · INT-005 | Forge + Lux | **Done (#291)** — S0 – S6 · 백엔드 · 클라 API | TASK-166 | 최상위 원칙 「오더를 잃지 않는다」 · PROP-007(예외 대기 · 짐 위치 보고 · 사람 종결 · 로봇 잠금). S0 – S6 · 백엔드 · 클라 API(`redirectHeldMission` · `fetchOrderEndings`) Done. 잔여 주인 = 화면 둘(「다시 운반」 · 종결 사유 통계 — 회신 31 반입 #222) TASK-214 A1. 설계 = [TASK-169_design.md](tasks/TASK-169_design.md) · 상세 = [tasks/TASK-169.md](tasks/TASK-169.md) |
| TASK-170 | Fleet 재시작 영속·복구 | MS-005 · MS-008 | INT-002 · INT-006 · INT-007 | Forge | **Done (#176)** | TASK-066 | 재시작 뒤 로봇이 인플라이트 실행을 재-발화하면 Fleet 이 재배차 없이 이어받는다 — 실 mTLS 3서버로 실증. 복구 정책 seam(`RecoveryPolicy` · `PersistPort`) + 로봇 보고 기반 `reconcile_binding`(ADR-051). 상세 = [tasks/TASK-170.md](tasks/TASK-170.md) |
| TASK-171 | `conduit` 네이티브 로봇 프로토콜 (Phase 1 MVP tracer) | MS-005 · MS-008 | INT-002 · INT-006 · INT-007 | Forge | **Done (#291)** — Phase 1 · Phase 2 · 실 3프로세스(TASK-067 #174) | ADR-052 · ADR-051 D2 | `probe-fleet-interface-conduit`(공개 `.proto` + tonic) · 재시작 fleet 이 `executing_task` 보고만으로 복구 · Phase 2(매처 게이트 · dispatch 충실도 · MQTT B2) #162 · #163. 이후 conduit 확장은 TASK-199 · 202 · 203 이 각자. 상세 = [tasks/TASK-171.md](tasks/TASK-171.md) |
| TASK-172 | 운영현황 하루 이력 (서버측 보존·집계, 달력일) | MS-008 | INT-002 · INT-007 | Forge + Lux | **Done (#170)** — TASK 완주 | 없음 | 운영현황 카운트 · 목록을 클라 200-cap 대신 서버 녹화 이력의 「오늘」(달력일 · 서버 로컬 TZ) 창 질의로 — 보존 기본 30일 · 설정 페이지. S0–S4 전부 완주. 상세 = [tasks/TASK-172.md](tasks/TASK-172.md) |
| TASK-173 | 설비 세 층 (타입 · 개체 · 배치) 정합 | MS-007 · MS-005 | INT-004 · INT-005 | Forge + Lux | **Done (#182)** — S1 · S2 · S3 완주 | ADR-062 | 설비가 두 신원을 갖던 것을 ADR-062 세 층으로 정합 — S1 타입 층 · S2 오버레이 `equipment_id` 참조 + 편집기 개체 고르기 · S3 설치 위치 · 미배치 필터 · 타입 교체. Fleet 무변경. 상세 = [tasks/TASK-173.md](tasks/TASK-173.md) |
| TASK-174 | 규약(직접 통신 프로파일) 기준정보 구현 | MS-007 · MS-005 | INT-004 · INT-005 | Forge + Lux | **Done (#187)** — ①–⑤ 완주 | ADR-060 S2 · ADR-063 | 규약 기준정보(조직 소유 · 버전 · 표준 시드) · 오버레이 `direct_comm` · 승격 핀 + compatibility 게이트 · 화면 ①–⑤ 완주, 후속 계약 ⓐⓑⓒ(참조 카운트 · `/pins` · 포트 통신 ID) · 화면 ⓓⓔ Done. 남은 후속 = ⓕ 설비 카드 오버라이드 축소. 상세 = [tasks/TASK-174.md](tasks/TASK-174.md) |
| TASK-175 | 배경 에디터 (벡터 편집 · 원점/스케일/회전 보정 · 새 버전 발행) | MS-007 | INT-005 | Forge + Lux | **Done (#205)** | ADR-064 | S0 서버 계약 → S1 골격 + 보정 도구 → S2 벡터 편집 → S3 e2e(끝점 끌기 → 저장 v2 → 재핀 → 레이아웃 편집기 타일 v2) 완주. 남긴 것 = B68 · 위저드 회전 칸. 상세 = [tasks/TASK-175.md](tasks/TASK-175.md) |
| TASK-176 | 기준정보 보강 (디자인 1차 수정 계약 ②–⑥) | MS-007 | INT-005 | Forge + Lux | **Done (#192)** | 없음 | 로봇 모델 치수 / 적재 · 인스턴스 배치 생성 · 배정 인스턴스 검증 + 피커 · 사용자 이력 + 로그인 감사 · 배경 버전 설명 — 서버 계약과 화면 전부. 인계 = TASK-177 · TASK-178. 상세 = [tasks/TASK-176.md](tasks/TASK-176.md) |
| TASK-177 | 공통 버전 모델 UX (ADR-065) | MS-007 | INT-005 | Forge + Lux | **Done (#193)** | — | 배경 · 규약 · 작업지시서 · 작업양식 넷의 버전 UX 공통화 — S0 서버 정합(restore · 작업지시서 승인 철거) · S1 공통 조각(`VersionTab` 등) · S2 넷 화면 정합. 시안 괴리 5는 일괄 시안 정리 회차로. 상세 = [tasks/TASK-177.md](tasks/TASK-177.md) |
| TASK-178 | 솔루션 1페이지 + 레이아웃 편집기 개편 (디자인 2차 C) | MS-007 · MS-005 | INT-004 · INT-005 | Forge + Lux | **Done (#199)** | — | 솔루션 한 페이지(좌 목록 · 우 임베드) + 편집기 개편 — 월드팩 = 승격 산출물 · 연동 참조표 · 포트 = 개체 소유 · 「배치 · 오버레이」 세그먼트 · 이동 잠금. 후속 후보 = 「정책」 칸(B60) 등, 실시간 `enabled` = TASK-179. 상세 = [tasks/TASK-178.md](tasks/TASK-178.md) |
| TASK-179 | 관제 실시간 `enabled` 오버라이드 (ADR-068) | MS-005 · MS-007 | INT-004 · INT-005 | Forge + Lux | **Done (#198)** | — | 라이브 솔루션 운영 오버라이드(여섯 대상) — S0 저장 + API(매니저 이상 · 승계 축 = 현장) · S1 Fleet 실효값 그래프 재구성 · 로봇 배차 제외 · 재시작 복원 · S2 꺼짐 도형 · 팝업 「사용」 · 가동률 분모. 발행된 오더는 못 막음(B58). 상세 = [tasks/TASK-179.md](tasks/TASK-179.md) |
| TASK-180 | 3차 마스터 시안 요청의 구현 몫 | MS-007 · MS-005 | INT-004 · INT-005 | Forge + Lux | **Done (#198)** | — | S1–S13 — 로봇 모델 폼 · 모델/타입 교체(ADR-069) · 인라인 편집 · 모델 접두어 · 라벨 규칙 · 실행 모드 화면(ADR-070 Am.1 = 라이브는 승격만 세운다). S8 보류 = 적재 자리 검사(TASK-169 뒤) · 후속 후보 = SW 계열 종류 표식. 상세 = [tasks/TASK-180.md](tasks/TASK-180.md) |
| TASK-181 | 시뮬레이터 시작 트리거 일원화 (ADR-070 구현) | MS-008 · MS-005 | INT-003 · INT-007 | Forge | **Done (#198)** | ADR-070 · ADR-043 · ADR-038 · TASK-180 S13 | 시뮬레이터를 켜는 경로를 솔루션 시작 하나로 — order-sim `running` 기본 false · `FLEET_STUB_ROBOTS` 0 · 결속 = 발행 게이트 · `ORDER_SIM_SCHEDULE` = `dev` 피처. 실기동 관통이 잡은 「정지가 시뮬레이터에 안 닿음」을 `release_simulation` 으로 수정. 상세 = [tasks/TASK-181.md](tasks/TASK-181.md) |
| TASK-182 | 규약의 소유자를 설비 개체의 포트로 + 양방향 규약 (ADR-063 A1 · ADR-066 A3) | MS-007 | INT-003 | Forge | **Done (#198)** | ADR-063 A1 · ADR-066 A3 · ADR-068 · TASK-178 S0 | 포트가 어떻게 말하는가(별칭 · 통신 ID · 규약)를 개체 포트 한 자리에 · 「사용」만 배치가 덮는다 · 양방향 규약(`both` · `bidirectional` · `branches`) 신설 · 승격 게이트 「통신 ID 없는 RF 포트」. S1–S5 완주. 상세 = [tasks/TASK-182.md](tasks/TASK-182.md) |
| TASK-183 | 포트 구성은 설비 개체가, 편집기는 배치와 배선만 (ADR-066 A4) | MS-007 | INT-003 | Forge + Lux | **Done (#198)** | ADR-066 A4 · ADR-063 A1 · TASK-182 · TASK-178 S0 | 포트의 정의(집합 · 셀 구조 · 별칭 · 방향 · 오프셋 · 규약 · 통신 ID)는 개체, 편집기는 설비 위치 · 접점 노드 · 배치 「사용」만. 타입 칸이 방향 · 오프셋을 선언하고 개체 등록이 복사 · 포트 어휘 정본을 기준정보 층으로. 상세 = [tasks/TASK-183.md](tasks/TASK-183.md) |
| TASK-184 | 링크는 방향 하나다 (ADR-072) | MS-005 · MS-007 | INT-005 | Forge + Lux | **Done (#200)** | ADR-072 · ADR-067 · ADR-068 | `RouteLink.direction` 은퇴 — 옛 입력은 `from_json` 한 자리에서 펼침(역방향 id `{id}–r`) · 저작 거절 422 · 오버레이와 운영 오버라이드 이행 · 편집기 방향 칸 제거. S1 core → S4 게이트 완주. 상세 = [tasks/TASK-184.md](tasks/TASK-184.md) |
| TASK-185 | 개체 포트 수 = 타입 (ADR-066 결정 4) | MS-007 | INT-005 | Forge + Lux | **Done (#200)** | ADR-066 D4/D9 · ADR-069 · TASK-184 | 개체 포트 수는 타입을 따르고 개체에서는 포트 속성만 — 개체 저장이 포트 집합 변경을 거절 · 타입 포트 수 변경을 기존 개체로 전파 · `ports_mismatch` 은퇴 · 기존 불일치 이행. 화면 몫 나머지는 디자인 4차 M12. 상세 = #200 세션 로그 |
| TASK-186 | 시뮬레이션과 실물은 접속 주소만 다르다 (ADR-073) | MS-008 · MS-006 | INT-003 · INT-007 | Forge + Lux | **Done (#291)** — S1 · S2 | ADR-073 · ADR-070 A2 · ADR-069 | 배정 = 개체 id 하나(`count` 은퇴 · 커미셔닝 id 조인) · 배정 탭 한 모양. S1 · S2 Done — 검증된 배정이 Fleet 에 0대이던 조인 결함 수정. 잔여 주인 = S3 접속 주소 계약 TASK-210 S0(이월 B64 흡수). 상세 = [tasks/TASK-186.md](tasks/TASK-186.md) |
| TASK-187 | 디자인 4차 반영 — 같은 대상은 한 조각으로 | MS-007 | INT-003 · INT-005 | Forge + Lux | **Done (#205)** | ADR-066 D4/D9 · ADR-072 | `CellArray` 모드 · 포트 표시 조각 하나 · 편집 카드 한 틀 · 여러 개 고르기 + 정렬 · 링크 쌍 렌더 · 규약 참조 표 — S1–S9 완주(S3 손질 = B62, #205 종결). 후행 = 노드 제약 `bidirectional` · 고아 오버라이드 행. 상세 = [tasks/TASK-187.md](tasks/TASK-187.md) |
| TASK-188 | 기준정보 CRUD · UX 정합 | MS-007 | INT-003 | Forge + Lux | **Done (#204)** | — | 삭제 계약(모델 · 운반물 409 · 배정 참조 · 배경 폴더 · 참조 수) · 행 `trash` · 타입 띠 「삭제」 · RBAC 행렬 · 액션 버튼 · 색 규칙 대조 — S1–S5 완주. 패키지 보관은 두지 않음. 상세 = [tasks/TASK-188.md](tasks/TASK-188.md) |
| TASK-189 | 시안 · 구현 디자인 정합 (추석 특별 ①) | MS-007 | INT-005 | Lux + Sage | **Done (#213)** | TASK-165 | 테마 층(tokens.json → `theme.ts`) · 공통 조각(페이지 머리 · 필터 · 빈 상태 · 마스터-디테일) · 33 시안 화면별 잔차 정리, B75 종결. Master 디자인 검수는 B76 으로 이월. 잔차 = `tasks/TASK-189_residuals.md` · 상세 = #213 세션 로그 |
| TASK-190 | 전체 소스코드 주석 정리 (추석 특별 ②) | 횡단 | — | Forge + Lux + Sage | **Done (#214)** | TASK-189 | 규칙 = 스킬 `code-comments`(계약 · 함정만 남긴다) — 주석 한글과 추적 흔적을 0 으로, 화면 문구 하드코딩 0, 분량은 그대로. 상세 = [tasks/TASK-190.md](tasks/TASK-190.md) |
| TASK-191 | 자가 등록 + 관리자 활성화 | MS-007 | INT-005 | Forge + Lux + Sage | **Planned (#212)** | — | 로그인 전 등록(Inactive) · Inactive 로그인 거절 · 관리자 활성화(역할 · 조직 배정) · `/signup` 화면. #140 확정 정책(시안 `Signup.dc.html`)이 Task 없이 미구현으로 남아 있던 것을 등재. 상세 = [tasks/TASK-191.md](tasks/TASK-191.md) |
| TASK-192 | 서버 발 문구 다국어화 (ADR-076) | MS-007 · MS-005 | INT-005 | Forge + Lux + Sage | **Planned (#213)** | TASK-190 | 오류 본문 코드 + 인자 · 게이트 판정 코드 · 시드 라벨 · 임무 이름 · 알람 · 클라 렌더 조각 + `server.*` 로케일 세 벌. TASK-190 에서 동작 변경인 i18n 을 떼어 냄 · 서버 한국어 문구 약 110줄. 상세 = [tasks/TASK-192.md](tasks/TASK-192.md) |
| TASK-193 | Fleet 부팅 시퀀스 · 종료 시퀀스 · 이중화 | MS-005 · MS-008 | INT-002 · INT-003 | Forge + Sage | **Done (#291)** — 결정 모두 확정 · §22 N1–N4 · L11 · G2 · R0–R4 · R7 · R8 · R10a/b · R11a–c · R12 · R16 · B90 M1–M4 | TASK-169 S0 | 부팅 · 종료 · 이중화(ADR-081 · ADR-082) — 이중화 전환 드릴 통과 · 관제 여럿 · 콘솔 L11(#252) · e2e G2(#253). 잔여 주인 = M5 · R5 드릴 TASK-211 S2 · R15 「B 만 새 버전」 TASK-211 S6 · R9 배포 문서 · R17 이중화 설명서 B113(〔L〕) · R6 콘솔 TASK-214 B5. 상세 = [tasks/TASK-193.md](tasks/TASK-193.md) |
| TASK-194 | 시간 동기화 (Solution · 관제 · 로봇) | MS-005 · MS-008 | INT-002 · INT-006 | Forge + Sage | **Done (#291)** — T0 · T1 · T3 | — | 대기 · 만료는 단조 시계, 벽시계는 기록용 UTC(ADR-080). T0 · T1 · T3 Done. 잔여 주인 = T2 콘솔(회신 32 반입 #222) TASK-214 B1 · T4 실 서비스 드릴 TASK-211 S5(선행 TASK-197 A3). 상세 = [tasks/TASK-194.md](tasks/TASK-194.md) |
| TASK-195 | 주행 서버 실시간 경로 (ADR-078) | 미배정 | INT-003 | Forge + Sage | **Done (#291)** — P1–P6 · P7 장치 쪽 · P8 코드 + 실물 합격(#278) · P9a · P9b · P9c(TASK-208) | — | P1–P6(가이드 = [rt_target_pc_guide.md](rt_target_pc_guide.md) · ADR-078 Am.1 · TPM = 장비마다 측정 #249 Master) · P7 장비 없이 되는 데까지(#250) · P8 인증 자동화 + 실물 합격(#278) · P9. 잔여 주인 = P7 `ethercrab` 어댑터 · 실기 드릴 · P8 꼬리(sudo 없는 추적 · 주행 부하 측정) B96 · 로봇 모델 파일 전달 TASK-197 A4. 상세 = [tasks/TASK-195.md](tasks/TASK-195.md) |
| TASK-196 | 알람 · 거부 사유를 사용자 언어로 | MS-007 · MS-005 | INT-002 · INT-006 | Forge + Lux | **Done (#219)** | TASK-193 R4 | L1–L4 — 알람 = 코드 + 값 · 사용자 언어 저장 · 거부 사유 `reason_code`(ADR-048 Am.3) · 설치 경로 · 임무 이름. 남은 = 운영자 롤백 거부(부르는 곳 생길 때). 상세 = [tasks/TASK-196.md](tasks/TASK-196.md) |
| TASK-197 | 에이전트 = 수행자 (표준 동작 · 얼림) | MS-008 · MS-005 | INT-006 · INT-008 | Forge + Sage | **Parked (#291)** — A0 · A1 Done · 트리거 = TASK-211 S6(A2-w) · 로봇 모델 파일을 손으로 놓지 않아야 할 때(A4) · TASK-211 S5 의 시계 드릴(A3) 중 먼저 | ADR-083 · TASK-065 · TASK-193 R11c | A0(`Exec` · 도구 패키지) · A1(DB 복귀 판정을 감시자로 · 드릴 통과) Done. 남음 = A2(크래시 루프 되돌림 · 한 번의 죽음 보고) · A2-w(안전해질 때까지 기다리는 설치) · A3(시간 → 호스트 키트) · A4(제거 · 정리 · 파일 보내기 · 스케줄) · A5(얼림) — 기술 의존 없음 · 소비처마다 트리거. 상세 = [tasks/TASK-197.md](tasks/TASK-197.md) |
| TASK-198 | 에이전트 파일 채널 (배포 · 수집 · 자리 선언) | MS-008 | INT-006 | Forge + Sage | **Planned (#231)** | ADR-083 · ADR-048 · TASK-197 | 현장 파일(SLAM 맵 중계 · 반사판 설정 일괄 · 로그 수집)을 관리 SW 매니페스트가 선언한 자리로만 주고받는다. 설계는 TASK-193 §22 뒤. 상세 = [tasks/TASK-198.md](tasks/TASK-198.md) |
| TASK-199 | ADR 빈 가지 메우기 (급한 것 당김) | MS-005 · MS-008 · MS-006 | INT-002 · INT-006 · INT-007 | Forge + Sage + Pulse(S9 · S10 N3) | **Done (#291)** — S1 – S9 · S10 설계 · N1 · N3 · N4 · D11 충전 계약 ① ②-a(#273) · 관제 충전 몫(#281) | B79 · B85 · TASK-195 · TASK-197 · ADR-085 | #232 감사의 영향 높은 빈 가지 — S1 – S9 · S10 설계 승인(ADR-085) · N1 ⑴–⑺ · N3 PIO 장치 · N4 · D11 ① ②-a · 관제 충전 몫 Done. B104 = ADR-086 · TASK-201. 잔여 주인 = S11 TASK-215 · N2 · N5 · N6 · 충전 관제 중계 TASK-216 · ②-b 편집기 · 도움말 + 디자인 36 TASK-214 B2. 상세 = [tasks/TASK-199.md](tasks/TASK-199.md) · [감사](../06_evolution/adr_gap_audit_2026-09-29.md) |
| TASK-200 | conduit 브로커의 로봇별 토픽 격리 (RSK-015) | MS-005 · MS-008 | INT-006 | Forge + Sage | **Done (#233)** | ADR-053 · ADR-041 · RSK-015 | 로봇마다 인증서 + 토픽 `/tenants/{robot}/conduit/…` + rumqttd tenant prefix 검증으로 격리 — K1–K4 완료, ADR-053 Am.1 · RSK-015 Closed. 남은 논의 = 접두를 못 붙이는 타사 VDA5050 로봇(TASK-142). 상세 = [tasks/TASK-200.md](tasks/TASK-200.md) |
| TASK-201 | 로봇 ↔ 운반물 참조 (ADR-086) | MS-008 · MS-007 | INT-002 · INT-006 | Forge + Lux + Sage | **Planned (#261)** | ADR-086 · ADR-039 · ADR-065 · ADR-085 | 슬롯이 받는 운반물 종류 · 로봇 적재 사실 · 미션 단위 판정(종류 · 무게 · `load_handling` = B103). 계획 = S1 Solution 기준정보(`Cell.payload_ids`) → S2 계약 → S3 관제 판정 → S4 작업양식 → S5 게이트 → S6 영향 → S7 화면. 상세 = [tasks/TASK-201.md](tasks/TASK-201.md) |
| TASK-202 | 관제 → 로봇 레이아웃 꾸러미 받기 (ADR-087) | MS-005 | INT-003 · INT-004 | Forge + Lux + Sage + Pulse(로봇 쪽) | **In Progress (#271) — S1 · S3 Done · S2 = TASK-203 S1 · 다음 S4** | ADR-087 · ADR-039 · ADR-052 · ADR-081 · TASK-200 | 해시 주소 꾸러미를 관제가 받기 순서를 정해 미리 받게 하고 교체 순간 켠다. S1 Done(#265 · `probe-world::layout_bundle` · 관제 월드가 레이아웃 정체성을 든다) · S3 Done(#271 · 로봇용 mTLS 리스너 `CONDUIT_FILES_LISTEN` · 인계가 URL 을 싣는다). 다음 = S4 관제 판단 → S5 관제 옵션 + 콘솔 칸 → S6 대역 로봇 드릴 → S7 문서, 로봇 쪽 = Pulse(S2 뒤). 상세 = [tasks/TASK-202.md](tasks/TASK-202.md) |
| TASK-203 | 관제 ↔ 로봇 인계 체계 (ADR-088) | MS-005 | INT-003 · INT-004 | Forge + Lux + Sage + Pulse(로봇 쪽) | **In Progress (#275) — S0 · S1 · S3 Done · S2 Done(시계 문턱 관제 옵션 남음 · 짐 = TASK-205 S3) · 리뷰 003 Done** | ADR-088 · ADR-087 · ADR-051 · ADR-039 · ADR-080 | 출생 신고 · InitRobot · SyncRobot · 운영 투입 조건. 계획 = S0 쥔 일 대조를 관제 무중단에도(계약 없이 · 먼저) → S1 conduit 계약(TASK-202 S2 흡수 · 시도 번호 · 상태 칸 · 토픽 셋) → S2 관제 인계 · 투입 판정 → S3 비상정지 걸쇠 · 멈춤 재전송 → S4 SyncRobot `layout` → S5 콘솔 → S6 드릴 · 문서, 로봇 쪽 = Pulse(S1 뒤). 상세 = [tasks/TASK-203.md](tasks/TASK-203.md) |
| TASK-204 | 로봇의 작업 수락 판정 (상태 + 알람 · ADR-079 Am.8) | MS-005 | INT-003 | Forge + Sage · 로봇 쪽 검토 = Pulse | **Done (#274)** — S1 – S5 · 남은 투입 판정 항목은 TASK-203 S2 | ADR-079 · ADR-011 · ADR-088 · ADR-055 | Master #274 「상태기계 + 알람 · 찰나의 경합에 판정 계층」. 계획 = S1 판정 함수(로봇 계층) → S2 로봇 관제 링크가 판정을 씀(#273 미커밋 초기화 거절을 대체) → S3 알람 보고에 작업 차단 표시 · 실행 축 보고(계약) → S4 관제 투입 판정(TASK-203 S2 와 함께 · 「알람 = 고장」 읽기를 정지 등급만으로) → S5 문서. 상세 = [tasks/TASK-204.md](tasks/TASK-204.md) |
| TASK-205 | 주문 사이의 짐 기억 · 단위동작 (ADR-035 Am.2) | MS-005 · MS-008 | INT-007 | Forge + Sage · 로봇 쪽 검토 = Pulse | **Done (#291)** — S1 – S5 · 화면 | ADR-035 · ADR-037 · ADR-088 · ADR-033 · PROP-007 | Master #275 「단위동작을 열어 준다」 — 받기로 끝나는 주문 · 놓기로 시작하는 주문을 그대로 수행하고 관제가 주문 사이 짐을 기억한다. S1 – S5 · 화면(#279) Done. 잔여 주인 = 짐 기억 원장 행 보존 정리 B39 · 짐 어긋남 알람 → 팝업 TASK-214 B0. 상세 = [tasks/TASK-205.md](tasks/TASK-205.md) |
| TASK-206 | 로봇 부팅 자가 검증 단계 | MS-005 · MS-010 | INT-003 | Forge + Sage · 로봇 쪽 = Pulse | **In Progress (#315)** — S0 · S1 · S1b · S2 · **S3** · **S4** Done(merge #315 `d1bb11d2` · S3 = 주 컨택터 기동 시험) · 다음 = S1c · S5(메인) | ADR-079 · ADR-011 · TASK-204 | **S1 Done(#292)** = 모든 감시 장치의 첫 응답 · 시한 초과 = `DEVICE_NO_ANSWER_AT_BOOT` Critical → `Idle` + `Fault` · `[self_test]` 필수. 다음 = S1b 리셋 두 가지 · `SystemPanelPort` · 종료 코드(Pulse) · S1c 에이전트 종료 코드(메인) · S4 에 S1 에서 넘어온 안전 센서 · BMS 점검. 상세 = [tasks/TASK-206.md](tasks/TASK-206.md) · ADR-090 |
| TASK-207 | 로봇 누적 데이터 (라이프타임 카운터) | MS-010 · MS-005 | INT-003 | Forge + Lux + Sage · 로봇 쪽 = Pulse | **In Progress (#293)** — S0 · S1 · S2(a – c) Done(merge `57778cdf`) · 다음 = S2d · S2e(Pulse) | TASK-089 · ADR-006 | **S1 Done(#292)** = 데이터 디렉터리(`ROBOT_DATA_DIR` · OS 기본 셋) · SQLite 저장소(스키마 버전 · 값이 줄지 않음 · 부품 · 사슬) · 기동 · OS 부팅 첫 생산자 · 도킹 표지 · 저장 실패 = `ROBOT_DATA_STORE_FAILED` Warning. 다음 = S2 생산자(Pulse) → S3 계약 · S4 관제 사본 · S5 Solution 사본(복구 = 사본 + 로컬 값) · S6 콘솔(메인). 상세 = [tasks/TASK-207.md](tasks/TASK-207.md) · ADR-091 |
| TASK-208 | 에이전트 관리 프로그램 자동 시작 | MS-008 | INT-006 | Forge + Lux + Sage | **Done (#285)** — S1 – S5(에이전트 · 계약 · Solution API · 콘솔 0102 · 문서) · 리뷰 002 처리 · R5 e2e 통과 · 전체 게이트 초록 | ADR-048 Am.8 · ADR-083 · TASK-195 P9b | 호스트를 다시 켜면 주행 서버를 띄우는 주체가 없었다(P9b 조사). 설정 네 칸 · 패키지 공통값 + 설치본 덮어쓰기 · 부팅마다 한 번 · 에이전트 재시작 = 옵션 · 멀티 OS. 상세 = [tasks/TASK-208.md](tasks/TASK-208.md) |
| TASK-209 | 알람 해제 조건 정비 (ADR-079 Am.10 처리) | MS-005 · MS-010 | INT-003 | Forge + Lux + Sage · 로봇 쪽 = Pulse | **In Progress (#293)** — S1 – S5 Done · 남음 S6 | ADR-079 Am.10 · ADR-035 Am.4 · B20 · TASK-206 | Master 「경고성 알림은 작업이 잘 되면 자동으로 지워져야」 → Am.10 → 점검: 해제 조건 없는 관제 이벤트 레인 알람 12(이벤트로 9 · 서 있는 알람 + 해제 증거 3) · 로봇 `PIO_TIMEOUT` · 등급 어긋남 셋 · 표기 넷. 상세 = [tasks/TASK-209.md](tasks/TASK-209.md) |
| TASK-210 | 주행 시뮬레이션 서버 (가상 로봇 N대 · ADR-070 단계 C) | MS-006 | INT-002 · INT-003 | Forge + Sage · 가상 로봇 조립 = Pulse 협의 | **In Progress (#296)** | ADR-070 · ADR-017 · ADR-073 · ADR-053 · TASK-129 · TASK-052 | **S0 Done**(#296 — D1 – D12 · ADR-070 Am.5 · `servers/robot-sim` · `robot-sim-serve`) · **S1 Done**(#298 — `fbea0af0` 명단 · TLS · 링크 · 개발 스택 두 대 · 통합 시험 / `bd2f17ea` 두 칸 시드 · 두 로봇 주문 드릴 / WSL 1 – 300 대 · 두 대 주행 주기 초과 0 · 리뷰 고침 `ba990d5d`). 50 대 이상 주행 측정 = TASK-220 S1 · 다음 = S2 기동 · S3 규모. 상세 = [tasks/TASK-210.md](tasks/TASK-210.md) |
| TASK-211 | 현장 시뮬레이션 시나리오 실행기 + 합격 시나리오 (ADR-093) | MS-006 | INT-002 · INT-003 | Forge + Sage · 대본 = Lux | **Planned (#290)** | TASK-210 S1 · TASK-212 · TASK-213 | ADR-093 D4 — 시나리오 = 파일 · 결과 = 숫자 · 공통 판정 주문 유실 0. 조각 = S0 설계(리허설 현장 포함) → S1 tracer(A) → S2 C 장애(TASK-193 드릴을 시뮬 운전 위로) → S3 E 운영자 대본 → S4 G → S5 D 72 h → S6 F · 리허설 현장(B91 · B92) → S7 ADR-075 결선. 상세 = [tasks/TASK-211.md](tasks/TASK-211.md) |
| TASK-212 | 주문 시뮬레이터 — 피크 · 수요 변화 · 상위 오동작 주입 (ADR-093 A · G) | MS-006 · MS-008 | INT-002 · INT-007 | Forge + Sage | **Planned (#290)** — 이월 B111 승격 | — | OSIM-003 피크 · 004 수요 변화 · 상위 오동작(재전송 · 없는 id 취소 = B32 · 순서 뒤바뀜 · 늦은 취소) · B107 ④. S1 · S2 = TASK-210 S3 전. 상세 = [tasks/TASK-212.md](tasks/TASK-212.md) |
| TASK-213 | 가상 장치 원인 주입 · 고침 (ADR-093 B) | MS-006 | INT-003 | Forge + Sage · 장치 = Pulse · 화면 = Lux | **Planned (#290)** — 이월 B99 승격 | 가상 장치(있음) | E-Stop · 필드 · 브레이크 · BMS · 통신 · 장치 무응답 · 이재 중 설비 실패(B106) · 주입은 가상 장치 입력으로만(ADR-093 D2). S0 계약 = 로봇 한 대에서도(TASK-210 을 기다리지 않음). 상세 = [tasks/TASK-213.md](tasks/TASK-213.md) |
| TASK-214 | 콘솔 구현 몫 (디자인 회신 31 · 32 · 33 · 36 · 37 나머지 · 🧭 둘 · 39 = B6 #310) | MS-007 | INT-005 | Lux + Forge + Sage | **Planned (#291)** — Master 결정 ④ | TASK-211(앞쪽 = S3 선행) | 회신은 왔고 코드가 남은 화면을 한 Task 로. 앞쪽 A1(31 다시 운반 · 종결 사유 통계 · `redirect`) · A2(33 관제가 읽지 못한 주문) = ADR-093 E 선행 · 뒤쪽 B0(37 알람 → 팝업) · B1(32 시계 · `stale_after_ms`) · B2(36) · B3 · B4(🧭 둘). 상세 = [tasks/TASK-214.md](tasks/TASK-214.md) |
| TASK-215 | 배정 대기 주문의 우선순위 · aging · 충전 조기 종료 | MS-005 | INT-003 | Forge + Lux + Sage | **Planned (#291)** — TASK-199 S11 분리 · Master 결정 ⑤ | TASK-212 | 할당이 `priority` 를 읽지 않는다(실어 나르기만). 배정 대기 줄 = 우선순위 · 접수 순 · 변경 입구(MES gRPC · 콘솔 · 감사) · aging 옵션 · 충전 조기 종료 옵션 셋. 순서 = TASK-212 S1 뒤 · TASK-210 S3 전. 상세 = [tasks/TASK-215.md](tasks/TASK-215.md) |
| TASK-216 | 설비 규약 실행 후속 (ADR-085) | MS-005 · MS-008 | INT-002 · INT-007 | Forge + Sage · 로봇 쪽 Pulse | **Planned (#291)** — TASK-199 S10 실행 후속 분리 | ADR-085 · TASK-199 | N2 승격 · 다이제스트 · 매체 게이트 · N5 시뮬레이션 한 경로(Pulse) · N6 VDA 매핑(TASK-142 와 함께) · R1 충전기 관제 중계 계약 · R2 설비 실시간 상태(문 · 엘리베이터). 편집기 칸 = TASK-214 B2. 상세 = [tasks/TASK-216.md](tasks/TASK-216.md) |
| TASK-217 | 운반물 판정 사다리 배선 (ADR-035 L1 · L2) | MS-005 | INT-003 | Forge + Sage · 로봇 쪽 Pulse | **Planned (#291)** — 이월 B26 재논의 1 | TASK-216 · TASK-205 · ADR-035 | 판정이 L3 하나만 써 기본 L2 현장의 예외 대기가 모두 사람을 기다린다. L1 로봇 `load` · L1 설비 센서(`PAYLOAD_PRESENCE_DETECTION`) · L2 핸드셰이크 정상 종료를 판정에. 현장 선례 = 센서 없는 로봇이 센서 있는 버퍼 포트에 들러 확정(#291 Master). 순서 = TASK-216 N5 뒤. 상세 = [tasks/TASK-217.md](tasks/TASK-217.md) |
| TASK-218 | 운반물 신원 추적 (개체 id · 스캔) | MS-005 · MS-008 | INT-003 · INT-007 | Forge + Lux + Sage · 로봇 스캐너 Pulse | **Planned (#291)** — B26 재논의 5 · Master 「꼭 해야 해」 | TASK-201 · TASK-219 · ADR-035 | 주문에 개체 id · 바코드 · RFID 스캔 능력 선언 · 스캔 = 신원 + 소재 확정 · 실패 = Unknown · 뒤바뀜 = 예외 대기. 지금 주문은 종류만 나른다. S0 = TASK-219 와 함께. 상세 = [tasks/TASK-218.md](tasks/TASK-218.md) |
| TASK-219 | 다중 적재 (한 로봇에 짐 둘 이상 · 슬롯별 적재 현황) | MS-005 | INT-003 | Forge + Lux + Sage · 로봇 쪽 Pulse | **Planned (#291)** — B26 재논의 5 · Master 「반드시 해야 하는 항목」 | TASK-201 · TASK-218 · ADR-086 | 토대 = ADR-086 슬롯. 슬롯별 짐 기억 · 연속 받기 · 부분 놓기 · 할당 · 보고 · 예외 대기를 짐마다. S0 = TASK-218 과 함께. 상세 = [tasks/TASK-219.md](tasks/TASK-219.md) |
| TASK-220 | 규모별 리허설 현장 (50 · 100 · 200 · 300 대 합성 현장) | MS-006 | INT-002 · INT-003 | Forge + Sage · 만드는 방법 = Master 논의 | **Planned (#296)** — Master 「실제 현장처럼 · 나랑 논의하면서」 · 순서 「그렇게 하기로」 | TASK-210 S1 · ADR-093 D4 · ADR-075 게이트 | S0 만드는 방법(Master 논의 · 한 주제씩) → S1 생성기 + 50 대(TASK-210 S1 주행 중 측정이 씀) → S2 100 · 200 · 300 대(TASK-212 S1 앞). 상세 = [tasks/TASK-220.md](tasks/TASK-220.md) |
| TASK-221 | 도킹을 도크 안으로 들어가는 경로로 (ADR-094 · ADR-089 대체) | MS-005 · MS-007 | INT-003 · INT-004 | Forge + Lux + Sage · 로봇 쪽 Pulse | **Done (#310)** — 디자인 요청 39 = TASK-214 B6 이관(Master 「권고대로」) · 이전: **In Progress (#305) — S0 – S6 · S3b Done · Pulse 재작성 · 포크 · S7 로봇 쪽 merge(`21136b46` · `da16ade9`) · S6 빈 DB e2e 초록** · **#306: S8 메인 계약 ✅(`93def0f0` · `7cf42f80` · `8aad8809`) · S7 메인 ✅(`8d5c74c9` · `92e43f28` · `bb478902` · `16b5326b`)** · **#308: S8 Pulse 실행 갈래 merge `4a617465` · `7b64a054` ✅ · 개발 DB 재시드 ✅(`c4c5f47b`) · 도크 드릴 ✅(개발 배경 랙 칸 `fb688de5` · `--fork` PASS) · 리뷰 R1 – R4 ✅ · REQ-072 · 073 · S8 N3 ✅(`70c27618`) — S0 – S8 Done** · 남음 = 디자인 요청 39(지도 · 편집기의 도크 · 진입 링크 표시 · 인식 거리 — 회신 대기) — Master 「ADR 갈아엎어야 하는 일 · 최우선」 · ADR-094 Accepted(#301) | ADR-094 · ADR-089 · ADR-066 · ADR-085 · ADR-087 · ADR-090 · B101 | S0 ADR-094 승인 · 문서 대체 → S1 링크 · 노드 칸 + `probe.layout.v2`(Pulse 를 먼저 푼다) → S2 `EquipmentStep` → S3 관제(이동에 작업 정보 · 자세 가드 걷기) → S4 승격 검사 → S5 오프셋 · 편집기 → S6 시드 · e2e → S7 걷기(Pulse merge 뒤) · Pulse 조각 = 도킹 재작성 → 포크 이재. 상세 = [tasks/TASK-221.md](tasks/TASK-221.md) |
| TASK-222 | PIO 단계 타임아웃 알람 · 주행 실패 알람 (ADR-085 §#310) | MS-005 · MS-006 | INT-002 · INT-006 | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#317)** — S1 · S5a Done · Pulse S2 · S3 Done(`45a32629` · `5fa15a8f` · merge #311) · S3b · S3c · S3d · S4 (가) Done(merge `88d93337` #313) · S4 (나) 로봇 Done(`51aaaafd`) · **S8 Done**(`7abbb5c5` · `8a6e7ec9` · 리뷰 003 `c796ac87` · Pulse `9edd3f01` merge `e51981d8`) · 남음 = S5 · S7 · S6 | ADR-085 D7 · D9 · §#310 · ADR-079 · P16 | Master #310 「PIO 타임아웃은 그 자체가 알람 · 알람은 함께 서고 모두 보고」 → T1 – T8 「권고대로」 · #309 단계 코드 = 원인(Warning) · Emergency = 상태 알람 · #311 `PIO_HALTED_IN_DOCK` 일반화 · 순간 알람은 다음 프레임에 한 번(S3d). 다음 = S7 계약(포트 pause 상한) · S5 번역(새 코드 54 · B20) · S6 드릴. 상세 = [tasks/TASK-222.md](tasks/TASK-222.md) |
| TASK-223 | 충전 규격으로 충전기와 로봇 모델을 짝짓기 | MS-005 · MS-007 | INT-002 · INT-006 | Forge + Lux + Sage | **Planned (#311)** | ADR-038 · ADR-085 · ADR-094 D8 · ADR-075 · B93 | Master #311 「충전 가능한 모델을 UI 에서 미리」 · 「설비 타입에 표준화 가능한지」 · 「보통 제조사 전용 규격, 미래에는 모름」 → 충전기 타입 · 로봇 모델이 각자 적는 충전 규격 이름(열린 어휘)이 같으면 짝 · 짝 목록 없음. 다음 = S0 ADR(판정 규칙 · 기존 `connector_type` 거취 · 백필). 상세 = [tasks/TASK-223.md](tasks/TASK-223.md) |
| TASK-224 | 충전 뒤 거취 옵션 · 충전기 점유 · 제자리 충전 | MS-005 | INT-002 · INT-006 | Forge + Sage · 로봇 쪽 Pulse | **In Progress (#317)** — 메인 S1 · S2 · S3 · S6 Done · Pulse S4 · S7 Done(merge `51aaaafd` · `e51981d8`) · 남음 = S5 드릴 | ADR-095 · ADR-094 D12-a · ADR-085 · ADR-075 · B93 | Master #313 「충전 완료 뒤 대기장소로 보낼지 · 그자리에서 기다리게 할지는 옵션」 · 「대기 노드」 · 「기본값은 wait_node」 → `policy_json` `charge.when_done` · 서 있는 로봇이 충전기를 점유 · 충전기 위에서 다시 충전 = 제자리. 다음 = S5 드릴(개발 스택 · Pulse 와 · `stay` 직접 PIO 포함). 알려진 한계 = TASK-224 §4. 상세 = [tasks/TASK-224.md](tasks/TASK-224.md) |
| TASK-225 | 행위 점검: 기동과 충전 뒤 진출 전에 로봇이 스스로 | MS-005 · MS-010 | INT-003 | Forge + Sage · 로봇 쪽 Pulse | **Planned (#316)** — S0 Done(ADR-090 D9 · 등재) · 다음 = S1 컨택터(Pulse) · S2 관제(메인) | ADR-090 D9 · D8 · ADR-091 · ADR-095 · ADR-085 · TASK-195 P7 · B96 | Master #316 현장 선례(충전 완료 뒤 진출 전 · 로봇이 스스로 · 실패 = 알람 · 하는/안 하는 모델) → 「권고대로」. 근거 = [tasks/TASK-225.md](tasks/TASK-225.md) |

- 묶음 머리 행: 마일스톤 = `MS-NNN — 이름`, 그 안의 단계 = `MS-NNN · Phase N — 이름`. #135 뒤에 등재한 Task 는 번호 순 한 묶음이다.
- `관련 Milestone` · `관련 Intent`: 여럿이면 ` · ` 로 잇는다. 마일스톤이 없으면 `미배정` · `횡단` · `—`.
- `담당`: `Forge` · `Lux` · `Sage` · `Pulse` 좌석 이름을 ` + ` 로 잇는다.
- `상태`: `**<낱말> (#세션)**` — 낱말 = `Planned` / `In Progress` / `Parked` / `Review` / `Done` / `Cancelled` / `Decomposed`. 부분 완료는 굵게 밖에 짧은 꼬리(`— S0–S4 Done`) · 보류 같은 단서도 꼬리로. `task_status_check.py` 가 이 칸의 `Done` 낱말로 Task 문서와 대조한다.
  - **`In Progress` = 남은 조각 중 적어도 하나가 `project_state.md` 다음 시작점 순서에 이름으로 올라 있고, 그 조각을 막는 것이 없다**(#291 Master). 남은 조각이 모두 트리거 · 다른 Task · 실물 · Master 결정을 기다리면 In Progress 가 아니다:
    - 핵심이 끝났으면 **`Done`** 으로 닫고, 남은 조각마다 **주인**(트리거를 적은 이월 행 또는 다른 Task 의 조각)을 정해 옮긴다 — 주인 없이 닫지 않는다.
    - 핵심이 남았으면 **`Parked`** 로 두고 꼬리에 트리거를 적는다(`**Parked (#291)** — 트리거 = …`).
  - 「디자인 회신 대기」는 `design/design-context.md` 열린 것 표의 디자인 몫 칸에 그 번호가 있을 때만 쓴다.
- `의존`: 식별자만(`TASK-*` · `ADR-*` · `B*` · `PROP-*`) 또는 `없음`.
- `비고`: 핵심 한두 문장(대략 200자 · 진행 중은 300자) + 상세 포인터(`tasks/TASK-*.md` 또는 세션 번호). 범위는 `~` 대신 `–`(물결표는 취소선이 된다).

---

## 셀 비대 방지 규칙 (R2 — #103 신설, 재발방지)

> 구 "경량 운영 규칙"은 "짧으면 파일 안 만든다"만 강제하고 **비대해질 때의 분리 트리거가 없어**, 다세션 Task가 registry 비고 셀에 누적됐다(#103 진단: TASK-137 셀 2,905자 등 다수). 아래로 교체한다.

**정리 시점 게이트 (#103 Master 결정) — 셀 크기보다 우선.**

- **"현재 작업에 맥락이 영향을 주는 Task"는 셀이 커도 건드리지 않는다.** 정의 = 진행 중이거나, Done이어도 **현재/근시일 슬라이스가 그 결정·코드·계약에 실제로 의존**하는 Task. 이런 Task를 정리하면 재개 맥락이 얇아져 오히려 손해 — churn 금지.
- **압축(정리) 대상 = Done/Cancelled 이고 (a) 소속 마일스톤 종결 또는 (b) 완료 후 충분히 지나(대략 5세션+) 현재 작업 맥락에 더는 영향이 없는 Task.** 이때만 세션 로그 포인터로 축약한다.

**처리 방식 (비대할 때).**

- **진행 중 / 근시일 재개** → 셀이 (a) **2세션 이상** 지속 · (b) **승인/리뷰 지점 2회 이상** · (c) 본문 **800자 초과** 중 하나로 비대하면 `tasks/TASK-*.md`로 분리하고 registry 셀은 `상태 + 핵심 1~2줄 + 파일 포인터`로 축약한다(churn 아님 — 활성 Task에 집 주기, 예: [tasks/TASK-059.md](tasks/TASK-059.md)).
  - 단, **맥락이 여전히 현재 작업에 영향을 주면** 파일 분리 대신 셀을 그대로 두는 것도 허용(재개 편의 > 바이트).
- **Done/Cancelled + 기간 경과(위 게이트 충족)** → registry 셀을 `상태 + 핵심 요약 + 세션 로그 #NNN 포인터`로 축약한다(세션 로그가 상세 1차 SSOT라 새 파일 불필요 — stale 방지).
- **짧은 작업**은 종전대로 이 문서 + 세션 로그만으로 관리한다(파일 불요).
- `문서 경로`는 `tasks/TASK-*.md`를 생성한 경우에만 채운다.
- `deliverable_plan.md`·`export_spec.md`의 WBS source로 이 문서를 우선 사용한다.
- `다음 액션`은 한 줄 지시로 유지하고, 다단계 상세 계획은 상세 Task 문서로 넘긴다.
