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
| 활성 Milestone | **MS-010 (Device & Attachment Framework) — Phase 1 완료 (#063)** — 행동 포트(TASK-081A~C/089B/107/108) + 인프라(TASK-082) + JoystickThread(TASK-083) 전부 Done. 잔여: Phase 2(TASK-084 Attachment Ports → 109/085) → Phase 3(086~088) |
| 활성 Task | **없음** — TASK-082 + TASK-083 **Done** (2026-06-16 #063). 다음: MS-010 Phase 2 TASK-084 (Attachment Ports) |
| 상태 | **Green** — MS-010 Phase 1 완료. 전체 워크스페이스 build 통과 + 1455 tests 0 failed (PROTOC 설정) |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-06-16 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | session_2026-06-16_001.md (#063) |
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

**Build Phase — 보류 해제 (Green).** **세션 #062 (2026-06-15)**: 보류 MS/TASK 문서를 ADR-016/017 룰북에 대조(5문서 병렬 감사) → MS-003/005/010/011 + task/milestone registry 정합화 수정 (R4 단일크레이트·R3 plugins 종류·`core/`→`ports/`·fleet-interface rename·Solution=`SimulatorControlPort` driver 본문·unblock 노트). **Review(Sage) 실측 6/6 → Human Review Pass → TASK-128 Done.** 코드 0(docs-only). ──── **세션 #061 (2026-06-15)**: TASK-128 핵심 완료 — **ADR-016 (Probe Variant Hexagonal Architecture) Accepted** (룰북 R0~R4 + 목표 트리 + D1~D6, robot hexagon 얇은 슬라이스로 컴파일 검증) → 6 Port 전부 `ports/` 이주 + `plugins/` 3종(strategies/adapters/devices) 정리 + **ADR-001/004/006/013 hard reset** (amendment trail 청산) + `probe-adapter`→`probe-fleet-interface` / `RobotAdapter`→`FleetInterfacePort` rename (DD-002 Resolved). 신규 PC Rust(winget)+protoc 설치, **전체 워크스페이스 1432 tests 0 failed**. 커밋 6개(4e2397c·347e1e4·f627edb·ccc4989·70e177d·5cc6265). 보류 milestone(MS-005/010 Phase2~3/011/MS-003) 전부 UNBLOCK — 재설계 불필요. TASK-128 Review/Done 전환 가능. ──── (이전 맥락) 세션 #060 (2026-04-25) 에서 두 본질 발견으로 긴급 스프린트 TASK-127A~D 전면 취소 + **TASK-128 Architecture Refactoring 신설 (long-running)**. 발견 1: Adapter/Interface/Port 단어의 사전적 정의가 AI/Human 사이 불일치 + Hexagonal 정통 driving/driven 이분법이 Probe 의 양방향 메시지 도메인에 부적합 + Strategy/Adapter Pattern 이 분류축에 혼합. 발견 2: probe_concept_design.md §6 재확인 결과 Probe = 5 hexagon (fleet/robot/simulator/agent/host) 비대칭 시스템 (도메인 3 + 외부시뮬 1 + 운영 1). TASK-128 룰북 (Probe Variant Hexagonal Architecture ADR) 확정 전까지 다른 TASK 진행 보류. 기존 작업 (1432 tests, clippy 0, MS-004 Phase 5 종결 + Infra/Quality 종결, MS-010 Phase 1 TASK-082/107/108 Done, 12 Port DeviceInfo 통일) 은 모두 보존. **세션 #055 (2026-04-25, TASK-107 Done)**: ProtectiveStopPort + PowerStatePort 행동 요약 포트 2종 구현. `protective_stop/` + `power_state/` 각 4-파일 slot 모듈 8 신규. Telemetry frame 미적용 (bool/scalar 질의). `SafetyZone` 4 variants (`HardwareProtective`/`SoftwareProtective`/`Warning`/`Custom` — Human 리뷰에서 Warning 추가 + `Ord` derive 긴급도 순 확정 + probe-device 배치 확정). workspace 1310 → **1355 tests (+45)**, clippy 0, fmt clean. 호출처 touch 0. **세션 #054 (2026-04-25, HC-2026-04-24-001 Resolved)**: ADR-012 Layer 1 행동 포트 `SafetyZonePort` → **`ProtectiveStopPort`** 리네임 (IEC 61800-5-2 / ISO 13849 Protective Stop 매핑). ADR-012 Amendment 2026-04-25 + 12 파일 문서/doc-comment 치환 완료 (ADR-006 매핑 표, ADR-013 슬롯 예시, task_registry TASK-107, MS-010 milestone, TASK-081A/B, knowledge_base 인사이트 #2/#3, project_state, my_state, `core/probe-device/src/{device_info,iomap/{mod,types,port}}.rs`). 메서드 시그니처 + `SafetyZone` enum 무변경. 실제 Rust `trait` 선언은 TASK-107 Planned 라 아직 없음 — 저비용 리네임. **세션 #053 (2026-04-24, TASK-081B Done — 단일 세션 A→B→C)**: MS-010 Phase 1 **VisionPort + IoMapPort 신규 정의 + `Point3D`/`CameraIntrinsics` `crate::types` 승격 (YAGNI 해제)** 완료. `vision/` + `iomap/` 각 4-파일 slot 모듈 8 신규. `VisionFrame` enum (Rgb/RgbDepth/Stereo) + `PixelFormat` 5 variants + VisionCapability 5 flags + StubVision. `IoMap` HashMap + `IoSignalValue` 5 variants + IoMapCapability 5 flags + StubIoMap. `ValidationError` 에 3 variants 신규 (`VisionBufferLengthMismatch` / `StereoBaselineInvalid` / `IoMapEmptySignalKey`). **7 Port 전부 `: DeviceInfo` 통일** (BMS/Contactor/Brake/Scanner/IMU + Vision/IoMap). workspace 1256 → **1310 tests (+54)**, clippy 0 warnings (초기 31건 doc_markdown/redundant_closure 해소 후), fmt clean. 호출처 touch 0. Human 2026-04-24 요청으로 **SafetyZonePort 리네임 논의** HC-2026-04-24-001 Open 등록 (TASK-107 착수 전 별도 세션 권장). **세션 #052 (TASK-081C Done)**: scanner + imu slot 모듈 분리. 기존 `sensor.rs` single-file (1252 lines) 을 `scanner/` + `imu/` 각 4-파일 slot 모듈로 분리, `types.rs` 는 3종 공통 (SensorStatus/SensorHealth/MountingPosition) 만 유지 (754→210 lines). scanner/imu domain 타입 각 slot/types.rs 이동. top-level `lib.rs` re-export 유지로 호출처 4곳 touch 0, `probe-robot/src/lib.rs:51` 단 1줄만 경로 갱신. workspace 1255 → **1256 tests (+1 `stub_imu_health_override` 대칭 추가)**, clippy 0 warnings (초기 4건 doc_markdown 해소 후), fmt clean. **세션 #051 (TASK-081A Done)**: MS-010 Phase 1 **DeviceInfo supertrait 흡수** (BMS/Contactor/Brake 3 Port) 완료. Human 브리핑 승인 → TASK-081 (umbrella) 을 Phase-series 로 분할 (**TASK-081A** supertrait 흡수 본 세션 / TASK-081B VisionPort·IoMapPort / TASK-081D 크레이트 해체). Essence Q1~Q7 Human 승인 — Q3 `DeviceInfo` 최소 3 메서드 (`device_id() -> &str` / `update_rate_hz() -> f64` / `health() -> SensorHealth`), Q4 ADR-012 Layer 1 과 직교, Q5 Connectable 는 TASK-082 위임. 산출물: `core/probe-device/src/device_info.rs` 신규 (trait + 8 단위 테스트) + `lib.rs` export + 3 Port (`bms`/`contactor`/`brake`/port.rs) supertrait 전환 + 4 Stub impl DeviceInfo 분리 + MinimalPort test fixture 갱신. edition 2024 trait upcasting 으로 `Box<dyn BmsPort>` → `&dyn DeviceInfo` 자동 cast. 호출처 (safety_thread/runtime/probe-tests) **touch 없음** (snapshot 경유 구조 덕분). workspace **1247 → 1255 tests (+8)**, clippy 0 warnings 유지, fmt clean.

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **TASK-123H Done (2026-04-22 #045)**: Clippy Drift Cleanup 시리즈 **Phase H — 최종 종결**. (H1) Human 요청 기반 over-allow 전수 감사 — 101건 fn-level `#[allow(clippy::...)]` 를 3 subagent 병렬 감사 (cast_* / float_cmp / 기타) → 14건 실제 조치: (i) `core/probe-device/types.rs` `pixel_to_point` 의 **불필요한 `#[allow(cast_precision_loss)]` 제거** (실제 `as` cast 없음, `f64::from(u32)` 만 사용 — stale allow), (ii) `cast_precision_loss` SAFETY 주석 9건 보강 (`lwma.rs` 3 + `odometry.rs:72` + `runtime.rs:396` + `sim_robot.rs` 3 + `astar.rs:390`), (iii) `cast_possible_truncation` + `cast_possible_wrap` SAFETY 1건 (`astar.rs:428 simplify_collinear` dir_of 8-neighbor delta ∈ {-1,0,+1}), (iv) stub `unnecessary_literal_bound` RATIONALE 3건 (`StubLocalization/Navigation/Perception::name` — trait `&str` vs `&'static str` contract), (v) float_cmp 7건 "missing RATIONALE" agent false positive 재검증 확인 (모두 이미 `// RATIONALE:` 주석 존재). commit `55fa969` (9 files +38/-1). (H2) CI `-D warnings` gate 실상 확인 — `.github/workflows/ci.yml:52` 이미 존재했으나 537 warnings 상태에서 실질 효과 없었고 **Phase G 완료로 실제 regression-gate 로 작동 시작**. `proto/probe-proto` (tonic-build auto-generated — 117 pedantic warnings 발생) 을 workspace lints 예외로 명시화 (Cargo.toml NOTE + Appendix C.9). **Appendix C.8 Verified pin at commit `55fa969`**. 최종 검증 4항: clippy 0 + 1162 tests + fmt clean + release build clean. **시리즈 종결** — 누적 537 → 0 warnings, 100건 `#[allow]` 전부 rationale, module-level `#![allow]` 0건, approx 크레이트 미도입 (시리즈 74건 float_cmp 전부 sentinel)
- **TASK-123G Done (2026-04-22 #045)**: Clippy Drift Cleanup 시리즈 Phase G — probe-tests + probe-adapter-vda5050 + probe-adapter + probe-adapter-sim + probe-event + probe-filter 수동 트리아지 → 0 warnings. **10 files +77/-0**. 실측 30 warnings (tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1). float_cmp 27건 fn-level `#[allow]` + RATIONALE — **3 패턴**: (i) literal pass-through 19건 (TaskSpec param / AgvPosition / JSON serde 가 적재한 literal 이 필드 strict 비교), (ii) paused-state snapshot 4건 (Pause 인터럽트 contract — byte-for-byte freeze), (iii) determinism 3건 (같은 seed=42 두 실행의 (x,y,battery) triple byte-identical). too_many_lines 2건 (`all_variants_serde_roundtrip` 112/100 + `type_name_matches_serde_tag_for_all_variants` 119/100 — exhaustive variant enum) fn-level `#[allow]` + RATIONALE. cast_precision_loss 1건 (`lwma.rs:368` `(i+1) as f64`, `i ≤ window_size=5`) fn-level `#[allow]` + SAFETY. **approx 크레이트 5차 연기 — 최종**: 시리즈 누적 74건 중 후보 0건. knowledge_base 인사이트 #5 에 "Phase G 3-sub-patterns" 추가. workspace 잔여 30 → 0 (**시리즈 누적 537 → 0**). 1162 tests 유지
- **TASK-123F Done (2026-04-20 #044)**: Clippy Drift Cleanup 시리즈 Phase F — probe-navigation-hierarchical-mppi + probe-runtime 수동 트리아지 → 0 warnings. **9 files +162/-19**. 실측 79 warnings (navigation 34 + runtime 45). cast_* 21건 fn-level `#[allow]` + SAFETY (A* 좌표 wrap, cost normalization bounded, epoch.elapsed u128→u64), similar_names 3건 (A* search + 통합 테스트 planner/smoother), float_cmp 4건 sentinel `#[allow]` (same-cell 0.0, determinism bit-exact seed), **manual_let_else 4건 실제 fix** (node_link.rs 3 + mppi.rs 1), **needless_pass_by_value 20건 fn-level `#[allow]`** (thread body 소유 자원), **# Panics/# Errors 섹션 15건 추가**, **used_underscore_binding 2건 rename** (async_bridge test). **approx 4차 연기** — float_cmp 4건 전부 bit-exact sentinel. workspace 잔여 114 → 30. 1162 tests 유지. knowledge_base 인사이트 #5 4번째 분기
- **TASK-123E Done (2026-04-20 #043)**: Clippy Drift Cleanup 시리즈 Phase E — probe-localization-reflector + probe-perception-traversal-grid 수동 트리아지 → 0 warnings. **5 files**. 실측 43 warnings (localization 18 + perception 25). cast_* 30건 fn-level `#[allow]` + SAFETY (grid 좌표 wrap, f64→u8/i64/usize 변환), similar_names 6건 (Procrustes centroid / AABB / weighted sum / 삼각 거리), **manual_let_else 2건 실제 fix** (let-else 변환), **missing_fields_in_debug** impl-level `#[allow]` (TraversalGrid cells Vec 의도적 생략). **approx 3차 연기** — float_cmp 0건. workspace 잔여 157 → 114. 1162 tests 유지. knowledge_base 인사이트 #5 에 "float_cmp 없음" 3번째 분기 추가
- **TASK-123D Done (2026-04-20 #041)**: Clippy Drift Cleanup 시리즈 Phase D — probe-robot 수동 트리아지 → 0 warnings. **10 files +118/-14**. float_cmp 37건 (15개 test 함수 — envelope/motion/motor/odometry/path_follower/runtime/safety/types) 전부 bit-exact sentinel 로 판명 → 함수/블록 단위 `#[allow]` + RATIONALE. cast_* 11건 (runtime battery drain, types world↔grid 2방향, odometry test literal) SAFETY + `#[allow]`. similar_names 2건 (quadsteer FK) 는 `fn forward` level `#[allow]`. many_single_char_names 1건 (bicycle-model IK 닫힌형 해), too_many_lines 1건 (shape_with_envelope), unused_self 1건 (max_steer_angle) `#[allow]`+RATIONALE. missing_errors_doc 1건 `# Errors` 섹션 추가, items_after_statements 1건 실제 fix. **approx 크레이트 2차 연기** (인사이트 #5 견고성 확인). 1162 tests 유지
- **TASK-123C Done (2026-04-20 #040)**: Clippy Drift Cleanup 시리즈 Phase C — probe-device (7) + probe-math (6) 수동 트리아지 → 0 warnings. 4 files +63/-5. 5x `missing_errors_doc` 는 `# Errors` 섹션 추가로 해결 (doc quality 향상), 5x `float_cmp` 는 모두 bit-exact sentinel 로 판명 → `#[allow]` + RATIONALE, 쿼터니언/Euler 네이밍 관례 3건 `#[allow]`. **approx 크레이트 도입 연기 결정** (Phase D~G 중 첫 non-sentinel 비교 지점으로). 1162 tests 유지. knowledge_base 인사이트 #5 승격
- **TASK-123B Done (2026-04-20 #039)**: Clippy Drift Cleanup 시리즈 Phase B — Workspace Auto-fix Pass. `cargo clippy --fix --workspace --allow-dirty --all-targets` + `cargo fmt --all`. 39 files changed (+374/-384), warning 537→247 (-290). 회귀 0 (1162 tests 유지). 성공기준 (≥200 감소) 초과 달성. Phase C~G 크레이트별 잔여 집계표 `tasks/TASK-123B.md` 에 기록. Commits: `c3b3a42` (refactor) + docs sync
- **TASK-123A Done (2026-04-20 #038)**: Clippy Drift Cleanup 시리즈 Phase A — Policy & Convention. `coding_convention.md` Appendix C 확정. TASK-123A~H 시리즈 등록
- **TASK-103 Done (2026-04-18 #037)**: Safety Degrade + Health Demand 체계 **10/10 완료 + Human Review 승인**. 전체 설계 + 실제 산출물 + Review Findings (RV-103-01~09) 는 `tasks/TASK-103.md` 에 보존. 부수 산출: ADR-005 Amendment #2 (MotionEnvelope 직교 축), TASK-101 Amendment (DCL/CCL + CURRENT_LIMIT_REPORTING), **RSK-009/010/011 (risk_register 승격)**, TASK-103R (RV-103-06 분리)
- **TASK-102 완료 (2026-04-18 #031)**: ContactorPort trait + types + StubContactorBank, `core/probe-device/src/contactor/` 모듈, 83 tests. Welded semantic 분리
- **TASK-101 Done + Amendment (2026-04-18 #030 원 + #032 amendment)**: BmsPort trait + 데이터 타입 + StubBms, `core/probe-device/src/bms/` 모듈, 58 tests. Amendment (세션 #032): DCL/CCL Option<f32> + `CURRENT_LIMIT_REPORTING` capability (12개째) + 8 tests → 66
- **ADR-013 Amendment 2026-04-18**: device 카테고리 Port 슬롯은 신규 크레이트 신설 X, `probe-device::{slot}` 모듈로 시작 (BMS + Contactor 두 사례 적용) — MS-010 일괄 해체 시점에 분리
- **ADR-005 Amendment #2 (2026-04-18 post-TASK-103)**: MotionEnvelope 직교 축 추가 — SafetySpeedLimit 과 독립 조합. VelocityShaper 단계에서 `safety_limit.apply → shape_with_envelope` 순으로 합성. 별도 ADR 승격 조건 명시
- **MS-004 Phase 5** 완료 (TASK-103) → **MS-004 Infra/Quality (TASK-123A~H)** 착수
- MS-003과 MS-004는 **병렬 진행 가능**

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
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

**#063: MS-010 Phase 1 완료 — TASK-082 + TASK-083 Done.** 다음 우선 행동:

1. **MS-010 Phase 2 — TASK-084 (Attachment Ports)** — AttachmentPort/ConveyorPort/LiftPort/ManipulatorPort + AttachmentState → `ports/` (ADR-016 R2). 진입 시 D2(정확한 크레이트 위치) 확정 필요. 이후 TASK-109(ValveControllerPort) / TASK-085(ControlRuntime\<T\>).
   - (병행 가능) **Teleop 3계층 (ADR-018)** — TASK-131(JoyAxes 원시축 amendment, 독립) → TASK-132(gilrs 드라이버) → TASK-133(TeleopBinding, TASK-084/085 의존). TASK-131 은 지금 바로 가능.
2. (드리프트) **clippy 1.96.0 신규 lint** — `core/probe-robot/src/motion.rs:1062` `unnecessary_trailing_comma` 1건 (TASK-083 무관, 선행 드리프트). CI `-D warnings` gate 영향 → TASK-123 류 후속 미니 정리 후보.
3. (환경) `--workspace` 빌드/테스트 시 `$env:PROTOC` 지정 필요 (`winget` protoc 경로). probe-device/probe-runtime 단독은 protoc 불필요.

> 룰북(R0~R4) + 목표 트리 + D1~D6 은 **ADR-016 (Accepted)** 에 확정. #060 의 개별 결정 후보 목록(분류축/디렉토리/명명/4단 동치 등)은 PROP-001→ADR-016 으로 해소됨.

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **세션 #063 (2026-06-16, MS-010 Phase 1 완료 — TASK-082 + TASK-083 Done)**: Human "MS-010 진행하자". (1) **TASK-082 종결**: registry In Progress vs task Review 불일치 발견 → `cargo test` 그린 확인 → 구현·리뷰는 #056 완료, Phase D(docs sync)만 잔여였음 → 5문서 동기화 → **TASK-082 Done**. (2) **TASK-083 (JoystickThread)** 단일 세션 A→B→C→D: Essence Q1~Q7 Human 승인 (Q3 staleness OR deadman→중립, Q6 control 중재 후속 분리). **Phase A** `ports/probe-device/src/joystick/` 4-파일 slot (JoyAxes/JoyButtons/JoystickCapability/JoystickState + JoystickPort: DeviceInfo + StubJoystick 풀스택 + StubJoystickNone, 13번째 device 포트, 16 tests). **Phase B** `core/probe-runtime/src/joystick_thread.rs` — 전용 std::thread RT(safety_thread 골격 재사용), JoystickCommand + SharedJoystickState + spawn + joystick_loop **staleness/deadman fail-safe→NEUTRAL** + catch_unwind, 6 tests. **Phase C** RobotProcess `attach_joystick` post-spawn + `joystick_command` + shutdown join 순서(device→joystick→supervisor→control→safety) + 1 통합 test. **검증**: workspace 1432 → **1455 tests (+23)**, 2-crate clippy 0, fmt clean, 전체 워크스페이스 build 통과(PROTOC). float_cmp 15건은 literal pass-through 로 fn-level `#[allow]`+RATIONALE (Appendix C 패턴). (3) **ADR-018 (Teleop Input Binding) Accepted** — Human 현장 경험("게임패드 매핑이 키네마틱스×어태치먼트마다 달랐다") 반영: 패드 입력 매핑을 3계층 분리(① JoystickPort 원시 입력·불변 / ② gilrs 게임패드 드라이버·보편 / ③ TeleopBinding ModelConfig·모델별). JoyAxes 차량의미축은 원시축으로 amendment 필요(TASK-131), gilrs 드라이버(TASK-132), TeleopBinding(TASK-133) 신규 등록. deadman=enable 버튼 홀드(teleop_twist_joy 선례). ⚠️ 선행 드리프트: probe-robot/motion.rs:1062 clippy 1.96.0 신규 lint 1건(무관).
- **세션 #062 (2026-06-15, 보류 milestone 정합화 + TASK-128 Done)**: 대기 MS/TASK 문서를 ADR-016/017 룰북에 대조(5 병렬 감사) → **MS-010**(R4 단일크레이트+R3 `plugins/devices/`, ADR-013→016 인용 이관, §3.2 크레이트구조 교체), **MS-011**(별도크레이트→`ports/`모듈+`plugins/adapters/`, `probe-adapter*`/`RobotAdapter`→fleet-interface/FleetInterfacePort, `builtins/`→`plugins/adapters/builtins/`), **MS-005**(`core/`→`ports/` Trait, orchestration→`plugins/strategies/`, Fleet sim-agnostic), **MS-003**(ADR-017 Solution=`SimulatorControlPort` driver 책임 본문 신설 — GAP 해소), **task/milestone registry**(naming/unblock/현재-진실 주석) 정합화. **Review(Sage) 실측**: `ports/` 6종·`RobotAdapter`/`probe-adapter` 잔존 0·ADR-013 Superseded·git 9커밋 일관 → 검증기준 6/6 → **Human Review Pass → TASK-128 Done**. F1(Cargo.toml:23 주석 정정). 코드 0(docs-only).
- **세션 #061 (2026-06-15, TASK-128 진행 방식 전환 + ADR-016 Accepted + robot 슬라이스 검증)**: 7주 공백 후 재개. AI(4.8) 진단 — churn 의 원인은 틀린 결정이 아니라 **middle-out 시공(servers/ 공백) + 층 안정성 역전(amendment trail) + 박스 개수 드리프트(#060 "5 hexagon"조차 §6.1 7컴포넌트 중 solution/client 누락) + 4단 동치 과명세**. → **PROP-001** (최소 룰북 R0~R4 + 목표 트리 + 얇은 슬라이스 검증 + D1~D6) 작성 → Master "권고대로 다 승인". → **ADR-016 (Probe Variant Hexagonal Architecture)** 신설. **검증**: 신규 PC Rust 툴체인 설치(winget Rustlang.Rustup) 후 robot hexagon 수직 슬라이스 — `core/probe-localization`→`ports/`, reflector→`plugins/strategies/`, `servers/robot` 신규 — `cargo build/run` 성공(exit 0, 1 tick) + 영향 4 크레이트 test 0 failed → **R1~R4 컴파일러 증명, ADR-016 Accepted**. E2(Strangler Fig) 첫 씨앗, 나머지 22 크레이트 기존 위치 유지(회귀 0). ⚠️ protoc 미설치로 전체 워크스페이스(1432) 미실행. 미커밋. 산출물: PROP-001, ADR-016, adr_registry, TASK-128, 슬라이스 코드, project_state/my_state/세션로그.
- **세션 #060 (2026-04-25, 긴급 스프린트 전면 취소 + TASK-128 신설)**: TASK-127B Phase B2 (probe-adapter*→interface* 리네임) 착수 직전, 디렉토리/명명 충돌 해결 과정에서 두 본질 발견. **(1) Hexagonal 정통/변종 의식화 누락**: AI/Human 이 Adapter/Interface/Port 단어 정의 다르게 사용 + 정통 driving/driven 이 Probe 양방향 도메인에 부적합 + Strategy/Adapter Pattern 이 분류축에 혼합. **(2) 5 hexagon 비대칭 시스템**: probe_concept_design.md §6 (line 322-330) + §7 (line 481-488) 재확인 → fleet (관제) / robot (주행) / simulator (주행시뮬, robot 코드 공유) / agent (SW 에이전트, OTA 운영) / host (order-sim, MES/MCS 시뮬) — 도메인 3 + 외부시뮬 1 + 운영 1 의 비대칭. Human 결정: 긴급 스프린트 전면 취소 (TASK-127A Done 유지, 127B/C/D Cancelled) + **TASK-128 Architecture Refactoring 신설 (long-running, In Progress)** + 룰북 확정 전까지 다른 TASK 진행 보류. 코드 변경 0. 산출물: TASK-128.md 신규, 127B/C/D Cancelled 처리, task_registry/project_state/my_state 동기화, 세션 로그 #060.
- **세션 #059 (2026-04-25, TASK-127B Phase B0/B1/B4 Done)**: Human 결정 **DD-002 = B1 즉시 실행** + **DD-004 = D2 전 ADR hard reset 정책화**. Phase 분할 결정 (B0 운영 룰 / B1 stale 정리 / B4 deferred 재확인 / B2 코드 리네임 별도 세션 / B3 ADR hard reset 별도 세션 / B5 sync+Done). **B0**: `decision_authority_matrix.md` 끝에 운영 룰 섹션 신설, **Rule 1 (ADR Hard Reset 원칙)** + **Rule 2 (Deferred Precedent 인용 금지)** 등록. 신규 ADR 즉시 적용, 기존 trail 은 B3+127C 정리. **B1**: `tasks/TASK-081D.md` 본문 재작성 (Cancelled, Phase 박스 제거), `milestones/MS-010:235` 갱신 (분리 → 영구 유지). ADR-013 amendment 박스 제거는 127C hands-off. **B4**: 외부 auto memory `project_slot_common_pattern.md` 갱신 (해제 트리거 MS-005/MS-012 명시 + Rule 2 적용 명시), MEMORY.md:17 인덱스 동기화. **DD-006 은 stale 인벤토리** — TASK-126 (Done #055) 으로 이미 4건 승격 완료. 인벤토리 본문에 stale 표기. 코드 변경 0. 다음 #060 B2 코드 리네임.
- **세션 #058 (2026-04-25, TASK-127A Done)**: 긴급 스프린트 첫 TASK 완료. `deferred_decisions_inventory.md` 신규 (6 entries). **DD-001** TASK-081D Cancelled 잔재 (TASK-081D.md:12 status=Planned + MS-010:235 stale) / **DD-002** adapter→interface 리네임 deferred (#022 추정) / **DD-003** slot-common 패턴 ADR-013 amendment 예정 (외부 auto memory) / **DD-004** ADR Amendment trail 누적 정책 적용 범위 미정 (ADR-013 한정 vs 전 ADR vs 신규 ADR부터) / **DD-005** probe-device 분리(2026-04-18) ↔ 영구 유지(2026-04-25) amendment 번복 — 메타 패턴 표본 / **DD-006** knowledge_base 인사이트 승격 후보 누적. Sage 리뷰 (Explore 5영역) 누락 0건 + ADR-004:160 / ADR-011:121 좌표 보강 + DD-006 좌표 정정. **127B 시작 시 Human 결정 2개**: DD-002 처리 후보 / DD-004 정책 범위. 코드 변경 0.
- **세션 #057 (2026-04-25, 긴급 스프린트 계획)**: TASK-086 진입 시도 중 deferred 결정 부채 2건 발견 (TASK-081D Cancelled 잔재, adapter→interface deferred) — 둘 다 새 결정의 잘못된 precedent 로 인용됨. Human 지시: 긴급 스프린트로 **TASK-127A~D 4 TASK 안에 누적 부채 전량 해소**. ADR 번복 amendment 누적 거부 → **hard reset** 방식 ("원래부터 이 결정이었던 것처럼" 재작성). 본 세션은 4 TASK 계획 + 파일 생성 + 세션 마감. 코드 변경 0.
- **세션 #056 (2026-04-25, TASK-082 Phase B~D)**: **DeviceTask + SensorUpdateTask + DeviceManager + RobotProcess 통합**. `device_task.rs` + `device_manager.rs` 신규. `Connectable::reset()` trait 추가 + dirty reconnect 계약. 이중 카운터 (`connect_failures`/`cycle_failures`) + auto_connect 옵션 (reconnect만 제어, 현재 연결 불간섭). shutdown 순서: DeviceManager → Supervisor → Control → Safety. workspace 1408 → **1432 tests (+24)**, clippy 0, fmt clean.
- **세션 #055 (2026-04-25, TASK-107+108 Done)**: **ADR-012 Layer 1 행동 포트 5종 전부 완성**. TASK-107: `ProtectiveStopPort` + `PowerStatePort`. TASK-108: `IdentificationPort` + `IndicatorPort` + `PositionFeedbackPort`. `protective_stop/` + `power_state/` + `identification/` + `indicator/` + `position_feedback/` 각 4-파일 slot 모듈 20 신규. IndicatorPort = 유일한 출력(command) 포트 (`set_mode(&self)` + Mutex). Human 리뷰: SafetyZone `Warning` 추가 + `Ord` derive 긴급도 순 + probe-device 배치 확정 + 관제 E-Stop은 `Interrupt` 별도 경로. **12 Port `: DeviceInfo` 통일**. workspace 1310 → **1397 tests (+87)**, clippy 0, fmt clean. 호출처 touch 0. 이전 #055 TASK-107 단독 블록 ↓ 삭제.
- **(이전 #055 TASK-107 단독)**: `ProtectiveStopPort` + `PowerStatePort` 행동 요약 포트 구현. `protective_stop/` + `power_state/` 각 4-파일 slot 모듈 8 신규. Telemetry frame 미적용 — 소비자가 bool/scalar 질의만 (기존 7 Port의 device-level 텔레메트리와 구별되는 새 패턴). `SafetyZone` 3 variants (`SoftwareProtective`/`HardwareProtective`/`Custom(u8)`) — Human 현장 도메인 지식 기반 reset 메커니즘 분류 (Warning/ProtectiveField 학술 분류 기각). ProtectiveStopCapability (`E_STOP`/`ZONE_MONITORING`/`MUTING`) + PowerStateCapability (`SOC_REPORTING`/`CHARGING_DETECTION`/`TEMPERATURE_AWARE`) 각 3 flags. Stub 4종. **9 Port `: DeviceInfo` 통일**. workspace 1310 → **1353 tests (+43)**, clippy 0, fmt clean. 호출처 touch 0. 다음: TASK-108 (Operational 3종) / TASK-014 / TASK-081D
- **세션 #047 (2026-04-22, TASK-100 + redesign + TASK-124 연속)**: **TASK-124 Done — probe-system I/O saturation 실구현**. TASK-100 Q7 redesign 에서 `IoIndicators::saturation` 가 sysinfo 0.38 미지원으로 `None` 이월된 것을 정식 TASK 로 승격 후 완료. `core/probe-system/src/io_backend.rs` 신규 (~300 LOC): `IoBackend` 공개 진입점 + `IoBackendImpl` enum 3 variant (Linux `Psi(PsiBackend)` / Windows `Pdh(PdhBackend)` / `Unsupported`). **Linux**: `/proc/pressure/io` 존재 확인 + `parse_some_avg10` free function (6 PSI parser unit tests). **Windows**: `PdhOpenQueryW` → `PdhAddEnglishCounterW(\\PhysicalDisk(_Total)\\% Disk Time)` → warmup Collect → sample 마다 Collect + `PdhGetFormattedCounterValue(PDH_FMT_DOUBLE)` + `clamp(0,100)/100` + `Drop::PdhCloseQuery`. `windows = "0.62"` target-gated dep (sysinfo transitive 와 major 일치, lock file 중복 없음). **workspace `unsafe_code="forbid"` 예외 처리**: probe-system Cargo.toml 에서 `[lints]` workspace 상속 해제, `unsafe_code="deny"` 로 완화 + FFI 모듈만 `#[allow(unsafe_code, reason="Windows PDH FFI...")]` (Appendix C.9 proto 선례 패턴 재사용). 각 `unsafe` 블록에 `// SAFETY:` 주석 부착. clippy `borrow_as_ptr` 2건은 `&raw mut _` 변환으로 대응. probe-system 27 → **30 tests** (+3 Win io_backend / +6 Linux PSI parser cfg-gated). workspace 1189 → **1192 tests pass**. clippy 0 warnings 유지 (Appendix C.8 regression-gate). fmt clean. 다음: ADR-005 Amendment #3 (RSK-009)
- **세션 #047 (2026-04-22, TASK-100 완료 + mid-session redesign)**: **TASK-100 Done**. (1) 초기 구현: `core/probe-system/` 신규, `sysinfo = "0.38"` 래핑, `SystemMonitorPort` + `SysinfoBackend` + `StubSystemMonitor`, raw `LoadAverage { one, five, fifteen }` 필드 포함 19 tests. (2) **Human 지적 → 전면 재설계** ("소비자가 플랫폼 분기 = 추상화 실패, Agent 의 본질 역할이 이런 정규화 아닌가?"). 소비자 질문부터 역순 설계 — Q7 신설: probe-system 이 플랫폼 의미 정규화를 수행, 소비자는 OS 무관 단일 임계값. (3) 재설계 결과 타입: `SystemSnapshot { timestamp_ms, core_count, uptime_seconds, cpu: Option<CpuIndicators>, memory: Option<MemoryIndicators>, disks: Option<Vec<DiskIndicators>>, io: Option<IoIndicators> }`. `CpuIndicators { utilization [0,1], pressure [0,∞), global_usage_raw_percent }` — pressure 는 Unix `max(0, load/core - 1)` / Windows `queue/core` 플랫폼 정규화 (의미: "초과 대기 비율"). `MemoryIndicators` 에 `available_ratio` + `swap_in_use_ratio`. `DiskIndicators` per-mount `available_ratio`. `IoIndicators::saturation` 은 **sysinfo 0.38 미지원으로 항상 None** (후속 TASK: Linux `/proc/pressure/io` PSI + Windows PDH `PhysicalDisk`). raw `LoadAverage` 타입 제거 (5/15분 이동평균은 원격 측 시계열에서 집계). (4) 크레이트 doc 에 지표 카탈로그 표 + 임계값 가이드 표 + 플랫폼 정규화 공식 기록. (5) 최종: 6 files / +~900 LOC / **27 신규 tests** (types 8 + stub 10 + sysinfo backend 9 — pressure 산술 cfg-gated 단위 테스트 포함). workspace 1162 → 1189 tests. clippy 0 warnings 유지 (`cast_precision_loss` SAFETY 4 + `cast_possible_truncation` SAFETY 1). **성능 주의**: `snapshot()` 수 ms syscall — 100Hz safety_thread 금지. 다음: ADR-005 Amendment #3 (RSK-009)
- **세션 #046 (2026-04-22)**: 개념 설계서(`probe_concept_design.md`)와 현재 진행 상황 크로스 체크 리뷰. Simulation-First, Capability 기반 확장, Rust 통일 및 Plugin 아키텍처 등 초기 컨셉이 훼손 없이 단단히 구현되고 있음을 확인. 향후 MS-003 및 클라이언트 연동(INT-005) 준비 제언. 다음 작업: ADR-005 Amendment #3.
- **세션 #045 (2026-04-22, TASK-123G + TASK-123H 연속)**: **TASK-123H Done — 시리즈 종결**. Human 요청 "과도한 allow 잘 판단" 기반 전수 감사. 3 subagent (cast_* / float_cmp / 기타) 병렬 감사로 101건 → 14건 실제 조치. **핵심 발견**: `probe-device/src/types.rs` `pixel_to_point` 의 `#[allow(cast_precision_loss)]` 이 완전히 불필요 (실제 `as` cast 없음, `f64::from()` 만 사용) — 이전 Phase 잔존. 제거 + clippy 재실행으로 확인. 그 외 cast_* SAFETY 주석 9건 보강 (lwma.rs recompute_sums/weight_total/update, odometry.rs update_from_wheels, runtime.rs step, sim_robot.rs tick/tick_navigate/tick_work inline, astar.rs octile_heuristic, astar.rs simplify_collinear dir_of), stub `unnecessary_literal_bound` RATIONALE 3건 (3 core port stubs). float_cmp 7건 "missing RATIONALE" agent finding 은 전부 false positive (이미 `// RATIONALE:` 주석 존재). H1 commit `55fa969` (9 files +38/-1). H2 CI gate 실상: `.github/workflows/ci.yml:52` 에 이미 `-D warnings` 존재 — 537 warnings 상태에서는 실질 효과 없었고 Phase G 완료로 regression-gate 로 실제 작동 시작. `probe-proto` (tonic-build auto-generated) 은 workspace lints 예외로 명시 (Cargo.toml NOTE + Appendix C.9). Appendix C.8 에 "Verified at commit 55fa969" pin. 최종: `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings + `cargo test --workspace` 1162 passed + `cargo fmt --all -- --check` clean + `cargo build --workspace --release` clean. 시리즈 누적: 537 → 0 warnings, `#[allow]` 100건 rationale 전수, module-level `#![allow]` 0건, approx 미도입. 다음: ADR-005 Amendment #3 (RSK-009)
- **세션 #045 (2026-04-22, TASK-123G 진행 단계)**: **TASK-123G Done** — probe-tests + probe-adapter-vda5050 + probe-adapter + probe-adapter-sim + probe-event + probe-filter 수동 트리아지. 실측 **30 warnings → 0** (tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1). **10 files +77/-0**. (a) float_cmp 27건 fn-level `#[allow]` + RATIONALE — **3 sub-pattern**: (i) **literal pass-through 19건** — `TaskSpec.with_param` / `AgvPosition` literal / JSON serde 로 주입된 f64 가 변환 없이 `pos.x / updated.x / state.x` 등 strict 비교 (`mapper.rs:238-239, 370-372, 399-400`, `types.rs:350`, `vda5050_mapping.rs:34-35, 104-106`, `state.rs:179-183`, `sim_adapter.rs:401-402`, `sim_robot.rs:310`, `vda5050 types.rs:350`), (ii) **paused-state snapshot 4건** — Pause 인터럽트 contract 로 position 이 byte-for-byte freeze (`adapter_robot.rs:75`, `sim_adapter.rs:363`, `sim_robot.rs:376`), (iii) **determinism 3건** — `sim_adapter_position_determinism` 이 같은 seed=42 두 실행의 (x,y,battery) triple byte-identical 검증 (tolerance 사용 시 determinism 회귀 은폐 — approx 부적절). (b) too_many_lines 2건 (`event.rs:231 all_variants_serde_roundtrip` 112/100 + `event.rs:352 type_name_matches_serde_tag_for_all_variants` 119/100) fn-level `#[allow]` + RATIONALE — exhaustive variant enum. (c) cast_precision_loss 1건 (`lwma.rs:368 (i+1) as f64`, `i ≤ 5`) fn-level `#[allow]` + SAFETY. **approx 크레이트 5차 연기 — 최종**: 시리즈 누적 (C+D+E+F+G = 74건 float_cmp) 중 후보 0건. production path tolerance 비교 첫 등장 시점 (TASK-123H 이후 또는 MS-005) 으로 최종 이월. knowledge_base 인사이트 #5 에 "Phase G 3 sub-pattern + 최종 결론" 추가. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` **0 warnings** (시리즈 누적 537 → 0). 다음: TASK-123H (CI `-D warnings` gate)
- **세션 #044 (2026-04-20)**: **TASK-123F Done** — probe-navigation-hierarchical-mppi + probe-runtime 수동 트리아지. 실측 **79 warnings → 0** (navigation 34 + runtime 45). **9 files +162/-19**. (a) cast_* 21건: astar.rs `fn search` (usize↔i32 bounds guard + usize→u8 direction idx in 0..8) / mppi.rs 8 cost fn impls (`usize as f64` for `traj.len()-1` ≤ MppiConfig time_steps ~100) / smoother.rs `compute_fillet_arc` (`.ceil() as usize` bounded arc steps) / control_thread.rs 4 thread bodies (`Duration::as_millis() as u64` + control_loop clamped delta_ms) 각각 SAFETY + `#[allow]`. (b) similar_names 3건: A* `search` fn (sx/sy/gx/gy/nx/ny 좌표 관례) + `planned_path_feeds_into_waypoint_planner` test + `astar_output_to_smooth_to_planner` test (planner/smoother/planned/smoothed) fn-level `#[allow]` + RATIONALE. (c) float_cmp 4건: `same_cell_returns_single_waypoint` (0.0 sentinel) / `planner_deterministic_with_seed` (bit-exact seed match) / `goal_cost_activates_near_goal` (far-goal 0.0 early-return) — 전부 bit-exact sentinel. (d) **manual_let_else 4건 실제 fix**: node_link.rs:393/397/401 (`compute_transition` 3 연속 match→let-else) + mppi.rs:851 (`MppiNavigator::update` goal 언래핑). (e) **needless_pass_by_value 20건 fn-level `#[allow]`**: spawn + control_loop + localization_loop + navigation_loop + perception_loop + safety_loop + SafetyThreadHandle::spawn — 모든 by-value arg 가 thread closure 로 move (channel endpoint / Arc / ShutdownSignal / Heartbeat / SharedState). 모듈 레벨 silence 회피, 최소 단위 유지. (f) **missing_panics_doc 11건 # Panics 섹션 추가**: SafetyInputs battery_status/contactor_status × 4 (mutex poisoning) + SharedHealthState envelope/demand × 4 + SafetyThreadHandle::spawn + RobotProcess::spawn + TickTimer::from_ms. (g) **missing_errors_doc 4건 # Errors 섹션 추가**: ControlThreadHandle::join + SafetyThreadHandle::join + RobotProcess::send_command + RobotProcess::shutdown. (h) **used_underscore_binding 2건 rename fix**: async_bridge.rs 2 tests 의 `_sync_cmd_tx` (실제 spawn arg 로 사용됨) → `sync_cmd_tx`. **approx 크레이트 4차 연기** — Phase F 4건도 전량 sentinel. 시리즈 누적 47건 (C+D+E+F) 에서 `approx` 후보 0건, Phase G 가 마지막 기회. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` 잔여 **114 → 30** (tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2 + filter 1). knowledge_base 인사이트 #5 4번째 분기 추가. 다음: TASK-123G (30건)
- **세션 #043 (2026-04-20)**: **TASK-123E Done** — probe-localization-reflector + probe-perception-traversal-grid 수동 트리아지. 실측 **43 warnings → 0** (localization 18 + perception 25). **5 files**. 부수: 세션 #042 Low finding 정정 (`TASK-123D.md` + `project_state.md` + `my_state.md` 의 "12 test 함수" 표기 → 실측 "15 test 함수" 로 일괄 정정, 8곳). 본 작업: (a) cast_* 30건: perception `InflationLayer::build_kernel`/`apply` (usize↔isize wrap × 8, cell_radius precision × 4), `compute_window_meta` (f64→usize with `.ceil()` × 3), `cost_at_distance` (f64→u8 decay bound), `center` (width/height precision) + localization `match_by_triangle` (f64→i64 hash key × 2), `detect_reflectors` (hit_count u32), `compute_center` (count/i precision × 2), test fixture 전량 SAFETY + `#[allow]`. (b) similar_names 6건: perception `polygon_grid_bounds` (AABB `min_wx/min_wy/max_wx/max_wy`) + localization `solve_pose` (Procrustes `cx_d/cy_d/cx_l/cy_l`) + `compute_center` (weighted sum `wx_sum/wy_sum`) + `match_by_triangle` (삼각 거리 `d_ik/d_jk`) — 전부 fn-level `#[allow]` + RATIONALE. (c) **manual_let_else 2건 실제 fix**: `reflector.rs:97` (`Some(ScanData::Scan2D(scan)) = &input.scan else { ...; return; }`) + `reflector_matcher.rs:79` (`Some(candidates) = dist_hash.get(&key) else { continue }`). semantic 등가 (TASK-123B 의 mppi.rs 선례와 동일 패턴, 회귀 0). (d) **missing_fields_in_debug**: `impl Debug for TraversalGrid` 에 impl-level `#[allow]` + RATIONALE (`cells: Vec<u8>` 최대 10^5 bytes 의도적 생략, `.finish_non_exhaustive()` 대안 대신 기존 `.finish()` 유지). **approx 크레이트 3차 연기** — Phase E 는 `float_cmp` 0건 (반사판 알고리즘 `.abs() < TOL` 패턴 선점). Phase F/G 에서 재평가. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` 잔여 **157 → 114** (navigation 40 + runtime 45 + tests 9 + vda5050 8 + adapter 5 + adapter-sim 5 + event 2). knowledge_base 인사이트 #5 에 "float_cmp 없음" 3번째 분기 추가. 다음: TASK-123F (navigation + runtime, 85건)
- **세션 #042 (2026-04-20)**: TASK-123D Post-Commit Review — `b7ee72c` + `0cce979` 커밋 재검증. `cargo clippy -p probe-robot --all-targets` 0 warnings 확인, `cargo test --workspace` 1162 passed 재확인. **Low finding 1건 식별**: `float_cmp` triage 요약 "12 test 함수" 가 실측 15곳 (`rg "#\[allow\(clippy::float_cmp" core/probe-robot/src` 기준) 과 불일치. 정정 위치 8곳 (`TASK-123D.md:77` + `project_state.md:45/50/92/102` + `my_state.md:76/94/167`). Closed. 세션 #043 에서 일괄 정정 수행
- **세션 #041 (2026-04-20)**: **TASK-123D Done** — probe-robot 수동 트리아지. **54 warnings → 0**, **10 files +118/-14**. (a) float_cmp 37건: 15개 test 함수 (`min_coerces_nan_inputs_to_zero` / `min_speed_dead_zone` / `scurve_stop_resets_acceleration` / `sanitize_accel_cap_behaviour` / `sanitize_velocity_factor_behaviour` / `readiness_3stage_default` / `readiness_custom_thresholds` / `readiness_blocks_drive_when_misaligned` / `initial_position` / `reset_position` / `advance_on_arrival` / `differential_ignores_lateral` / `config_builder` / `speed_limit_none_no_restriction` / `velocity_command_zero`) 에 함수/블록 단위 `#[allow(clippy::float_cmp)]` + RATIONALE — 생성자 pass-through / 대수 통과 / stepwise 함수 / 아키텍처 contract / sentinel 반환의 5 패턴 중 해당 사유 명시. (b) cast_* 11건: `runtime.rs` battery drain (u64→f64, delta_ms ≤ 10^4) / `types.rs` world_to_grid (`f64→usize` with `is_finite()` + `<0.0` + `>=width` 3단 가드) / `types.rs` grid_to_world (`usize→f64`, ≤ 2^52) / `odometry.rs` test literal `FRAC_PI_2*1000` 각각 SAFETY + `#[allow]`. (c) similar_names 2건 (quadsteer FK): `fn forward` level `#[allow]` + RATIONALE (front/rear axle vx/vy domain). (d) many_single_char_names (bicycle-model IK 닫힌형 해 `v, omega, e, a, b, c`) / too_many_lines (`shape_with_envelope` 3축×2모드 pipeline) / unused_self (`max_steer_angle` 향후 per-robot 확장 보존) 각각 `#[allow]` + RATIONALE. (e) missing_errors_doc (`set_battery_thresholds`) → `# Errors` 섹션 추가. (f) items_after_statements (`ancestors`) → const 를 let 위로 이동 (실제 fix). **approx 크레이트 2차 연기** — Phase D 37건도 전량 bit-exact sentinel 로 판명, 인사이트 #5 견고성 확인. Phase E~G 로 재이월. `cargo test --workspace` **1162 passed / 0 failed / 2 ignored** (baseline 동일). `cargo clippy --workspace --all-targets` 잔여 157건 = Phase E/F/G 대상. 다음: TASK-123E (localization 17 + perception 25)
- **세션 #040 (2026-04-20)**: **TASK-123C Done** — probe-device + probe-math 수동 트리아지. **13 warnings → 0**, **4 files +63/-5**. (a) probe-device 7건: `missing_errors_doc` 5건 (types.rs `LaserScan2D/PointCloud3D/DepthImage/ScanData::validate` + `ImuData::validate_for_capabilities`) 는 `# Errors` 섹션 추가로 해결, `float_cmp` 2건 (sensor.rs `MountingPosition::ORIGIN.x/yaw == 0.0` — const literal reads) 은 bit-exact sentinel 로 판단 `#[allow(clippy::float_cmp)]` + RATIONALE. (b) probe-math 6건: `many_single_char_names` (`Quaternion::new(w,x,y,z)`) + `similar_names` 2건 (`to_euler` 의 `sinr_cosp/siny_cosp`, `cosr_cosp/cosy_cosp`) + `float_cmp` 3건 (odometry `inverse_odometry_zero_dt` — `if dt.abs() < DT_EPSILON { return (0.0,0.0,0.0); }` short-circuit) 모두 `#[allow]` + RATIONALE. **approx 크레이트 도입 연기** — 계획서의 "첫 도입 예상" 은 실제 5건 float_cmp 전부 bit-exact sentinel 로 판명되어 Appendix C.3 상 `#[allow]` 가 올바름. 첫 non-sentinel 비교 지점 (Phase D~G 중) 으로 도입 연기. (c) knowledge_base 인사이트 #5 승격 — "float_cmp triage: bit-exact sentinel vs. tolerance 분기". (d) 대화 규칙 피드백 — Human "대화체가 마음에 들지 않는다" → `.cowork` communication_convention 확인 후 존댓말 convention 준수 메모리 저장 (`feedback_tone_formal_korean.md`). 1162 tests 유지 (0 failed). 다음: TASK-123D (probe-robot 54)
- **세션 #039 (2026-04-20)**: **TASK-123B Done** — Workspace Auto-fix Pass. `cargo clippy --fix --workspace --allow-dirty --all-targets` 일괄 + `cargo fmt --all`. 실측 baseline **537 warnings** (TASK-123A 추정 ~400 대비 +137). Post-fix **247 warnings** — **-290 (-54%)**, 성공기준 (≥200) 초과 달성. 39 files changed, +374/-384. 회귀 0 (1162 passed / 0 failed / 2 ignored, baseline 동일). Policy 위배 점검 통과 — `#[allow]`/`#![allow]` 신규 추가 0, 신규 `as` cast 0. 자동 변환된 주요 lint: `doc_markdown` / `uninlined_format_args` / `cast_lossless` / `single_match_else` / `manual_midpoint` / `range_plus_one` / `cloned_instead_of_copied` / `bool_to_int_with_if` / `#[must_use]` / trait impl `&str` → `&'static str`. semantic-touching 변환 (`match X { A => .., _ => .. }` → `if let A = X { .. } else { .. }`) 은 kinematics.rs 4건 + mppi.rs 1건 + reflector_detector 1건 — 회귀 테스트로 등가성 확인. Phase C~G 입력용 per-crate 잔여 집계: robot 54 / navigation 40 / runtime 45 / device 7 / tests 9 / perception 25 / localization 17 / math 6 / vda5050 8 / adapter 5 / adapter-sim 5 / event 2 / filter 1 / profile 0. Commits: `c3b3a42` (refactor) + docs sync. 다음: TASK-123C (probe-device 7 + probe-math 6, `approx` 도입)
- **세션 #038 (2026-04-20)**: **TASK-123A Done** — Policy & Convention. `coding_convention.md` Appendix C 확정 + TASK-123A~H 시리즈 등록. Essence Q1~Q7 Human 승인
- **세션 #037 (2026-04-18)**: **TASK-103 Step 10 완료 → Review 전환** — 문서 동기화. (1) `TASK-103.md` Phase I ✅ + 실제 산출물 섹션 (safety.rs 폴더 전환 미이행 명시). (2) `TASK-101.md` Amendment 2026-04-18 (#032) 박스 — DCL/CCL Option<f32> + `CURRENT_LIMIT_REPORTING` capability + 8 tests, 사유: TASK-103 PowerEnvelope DCL-first 요구. (3) `ADR-005` Amendment #2 (post-TASK-103) — 파이프라인 다이어그램 갱신 + MotionEnvelope 직교 축 정의 + 분리 의도 (AlarmGrade discrete vs BMS 연속, commanded velocity clamp vs accel cap, decel 영향 없음 등) + 별도 ADR 승격 조건 3가지. (4) `task_registry.md` TASK-103 Review 전환. (5) MS-004 milestone TASK-101 Amendment 표기 + TASK-103 Review + 누적 1162 tests. **테스트 델타 0 (문서 전용)**. 산출물은 TASK-103.md, TASK-101.md, ADR-005, task_registry.md, MS-004, project_state.md, my_state.md, 세션 로그 #037
- **세션 #036 (2026-04-18)**: **TASK-103 Step 9 완료** — probe-tests 통합 시나리오 4건. `safety_bms_integration.rs` 신규, `SafetyTestRig` + `wait_until` 폴링. 4 scenarios (battery drain / charge stagnation / contactor Closed / ThermalRunaway) 10× flake-free. 추가 발견: Rust/clippy 1.94.0 drift ~70건 → `TASK-clippy-drift-1.94` 후보. **1162 tests (+4), 0 failed**
- **세션 #035 (2026-04-18)**: **TASK-103 Step 8 완료** — VelocityShaper dynamic cap. `shape_with_envelope` + `tick_with_envelope` + control_thread envelope 플로우. 브레이크 power-logic 미모델링 발굴 → `TASK-089B` 후보. **1158 tests (+23)**
- **세션 #034 (2026-04-18)**: **TASK-103 Step 7 완료** — SafetyInputs atomic snapshot + SharedHealthState + 3 monitor 통합
- **세션 #033 (2026-04-18)**: **TASK-103 Step 6 완료** — SafetyMonitor 리팩터, SoC band hysteresis, worst-wins 집계
- **세션 #048 (2026-04-23, TASK-125 Phase A~E 전량 단일 세션)**: (i) 4대 진입점 컨텍스트 5-field 복원 (`4f72091` + `dbe52db`). (ii) **ADR-005 Amendment #3 + TASK-125 Done — RSK-009 Closed**. Phase A (Essence Q1~Q7 + ADR 섹션 + Driver contract 서브섹션 + TASK 등록, `545e9f7` + `bbc4ce5`): Q1 소스 = `battery.max_cell_temp_c` 스칼라 (snapshot.rs 가 이미 `max(cell_temps.max(), pack_temp)` 상한 집계 완료), Q2 3단계 Warning/Danger/Emergency (Caution 은 DerateTable factor 0.8 과 중복), Q3 기본 50/55/60/-10°C + **`set_thermal_thresholds()` API + UI 설정 가능** (Human 수정), Q4 MotionEnvelope 와 직교 (accel cap vs velocity cap), Q5 BMS flag 와 worst-wins 독립 bump, **Q6 Human 재정의**: NaN/Inf 만 Emergency, "데이터 부재" 는 driver 책임 경계 (serial 간헐 패킷 손실을 Emergency false-positive 로 확대 금지, Human 지적), Q7 단위 8~10 + 통합 1. Phase B (`safety.rs` 코드, `a7c0ea7`): `ThermalBand` enum + 4 field + `set_thermal_thresholds` (finite + monotonic + hysteresis gap validation) + `classify_thermal` (NaN/Inf 가드 + 고온 ladder + 저온 sentinel + 2°C Danger→Warning hysteresis) + `check()` bump 추가. snapshot.rs 무변경. Phase C (probe-robot 단위 16, `054d586`): threshold 5 + sensor fault 2 + hysteresis 3 + worst-wins 1 (RSK-009 regression + inverse) + validation 5. Phase D (probe-tests 통합 1, `d111d70`): `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` — flag empty ladder 25→47→52→57→62°C, dual-axis `climb()` helper (grade + thermal demand 둘 다 수렴), 축 독립성 (47°C: AlarmGrade=None + ThermalDemand=Monitor) + RSK-009 core (62°C + flag empty → Emergency) + 10× flake-free. Phase E (docs sync): risk_register RSK-009 Closed, TASK-103 RV-103-01 Resolved, task_registry / MS-004 / TASK-125 / project_state / my_state / session log. workspace 1192 → **1209 tests** (+17). clippy 0 warnings 유지 (Appendix C.8 regression-gate).
- **재개 지점**: TASK-081B Done + HC-2026-04-24-001 Resolved (`ProtectiveStopPort` 확정) — Human 방향 선택 대기. 후보: TASK-014 / TASK-107·108 / TASK-081D / knowledge_base 인사이트 승격.
- **세션 #054 (2026-04-25, HC-2026-04-24-001 Resolved — `SafetyZonePort` → `ProtectiveStopPort` 리네임)**: 이전 세션 #053 에서 열린 HC-2026-04-24-001 을 본 세션에서 처리. Human 승인: "1순위 승인, Zone 이라는 단어가 목적 전부 반영 못함" → **`ProtectiveStopPort`** 확정. **근거**: (1) IEC 61800-5-2 SS1/SS2 + ISO 13849 "Protective Stop" 산업 표준 매핑, (2) Port 본질 (정지 trigger 소스 — E-Stop + Zone 침범 통합) 이 이름으로 드러남, (3) `SafetyMonitor`(소비자) ↔ `ProtectiveStopPort`(입력 소스) 역할 분리가 명확, (4) "Zone" 이 메서드 파라미터에 이미 등장 (중복 제거). 후보 5개 비교 (ProtectiveStopPort / SafetyStopPort / HazardDetectionPort / StopSourcePort / SafeguardPort) 후 1순위 채택. **변경 범위**: ADR-012 Amendment 2026-04-25 신규 섹션 + trait 정의 line 43/74/85 + Tier 표 line 95 + ADR-006 매핑 표 line 115 + ADR-013 슬롯 예시 (`probe-port-safety-zone/` → `probe-port-protective-stop/`) / task_registry TASK-107 행 / MS-010 milestone TASK-107 행 + Layer 1/2 다이어그램 / TASK-081A (장점 설명 + Q4) / TASK-081B (추가 결정 + 후속 표) / knowledge_base 인사이트 #2 + #3 / project_state (HC Resolved + 표/재개 지점/다음) / my_state / `core/probe-device/src/{device_info,iomap/{mod,types,port}}.rs` doc comments 5곳. 메서드 시그니처 **무변경** (`emergency_stop_active()` + `is_zone_violated(zone: SafetyZone)` 유지). `SafetyZone` enum 자체도 유지 (분류 데이터 성격). 실제 Rust `trait` 선언은 TASK-107 Planned 라 아직 없음 — 전부 문서/doc-comment 수준 저비용 리네임. 다음: Human 방향 선택 대기
- **세션 #053 (2026-04-24, TASK-081B Done — 단일 세션 A→B→C)**: Human 지시 "커밋하고 TASK-081B 시작하자" → 이전 세션 #052 (TASK-081C Done) 2 커밋 (`f6deca1` refactor + `842ea7d` docs) 생성 후 본 세션 시작. Essence Q1~Q7 + 주의점 3건 제시. Human "제안대로 승인, Point3D는 권장안대로 types로 승격" → Q1~Q7 권장안 + 주의점 3 수용, 주의점 2 기각 (Point3D 도 승격). Human 질문 "SafetyZonePort가 뭐하는거였지?" → ADR-012 설명 후 "나중에 리네임 논의 한번 해야겠네" → HC-2026-04-24-001 Open 등록 (#054 에서 Resolved). Phase A (scaffolding: TASK-081B 상태 In Progress + registry/milestone/state + TASK-107 비고 + HC Open + 세션 로그 #053) → Phase B (B.1 Point3D+CameraIntrinsics 승격 + scanner/types.rs import 전환, B.2 vision/ 4 신규, B.3 iomap/ 4 신규, B.4 lib.rs re-export + 초기 31건 doc_markdown/redundant_closure 해소 + workspace 검증) → Phase C (docs sync + Done 마킹). `VisionFrame` 3 variants 중 `RgbDepth` 는 Scanner 의 `DepthImage` 재사용 (타입 일관성). `IoSignalKey = String` (tag 의미론적). 7 Port 전부 `: DeviceInfo` 통일 완성. workspace 1256 → **1310 passed / 0 failed / 6 ignored**. clippy 0 warnings (Appendix C.8 regression-gate 유지). fmt clean. 다음: TASK-014 / SafetyZonePort 리네임 / TASK-107·108 / TASK-081D / knowledge_base 인사이트 승격
- **세션 #052 (2026-04-24, TASK-081C Done — 단일 세션 A→B→C)**: Human 지시 "브리핑 건너뛰고 TASK-081C 진행" → Essence Q1~Q7 + MountingPosition 소속 + types.rs 이름 유지 권장안 Human 승인. Phase A (scaffolding: TASK-081C 상태 In Progress 전환 + registry/milestone/state/my_state/세션 로그 #052 sync) → Phase B (code: scanner/ + imu/ 각 4-파일 slot 모듈 신규 + types.rs 3종 축소 + lib.rs re-export 갱신 + probe-robot/src/lib.rs:51 1줄 touch + sensor.rs 삭제 + 초기 4건 doc_markdown warning 해소) → Phase C (docs sync + Done 마킹). 5 Port 전부 `: DeviceInfo` 로 통일 완성 (BMS/Contactor/Brake + Scanner/Imu). `Point3D`/`CameraIntrinsics` 는 scanner/types.rs 내부 유지 (VisionPort 설계 시 공용화 재평가). test 재배치 시 imu 의 `stub_imu_health_override` 대칭 추가 +1 test. workspace 1255 → **1256 passed / 0 failed / 4 ignored**. clippy 0 warnings (Appendix C.8 regression-gate). fmt clean. 다음: TASK-014 / TASK-081B / TASK-107·108 / knowledge_base 인사이트 승격
- **참조**: TASK-103R 는 `tasks/TASK-103R.md`. 구현은 `core/probe-tests/src/safety_bms_integration.rs` 의 module-level `converge_to` helper + scenario 5~9. 선행 TASK-125 의 continuous thermal path (`safety.rs` `classify_thermal`) 와 ADR-005 Amendment #3 에 의존. CI `-D warnings` gate (`.github/workflows/ci.yml:52`) + Appendix C.8 Verified at `55fa969` 유지.
- **세션 #049 (2026-04-23)**: (i) RSK-010 / RSK-011 cross-ref 각인 — MS-005 milestone "설계 시 해소해야 할 Open Risks" 섹션 신설, task_registry TASK-049 / TASK-104 비고 명시. (ii) **TASK-103R Done 단일 세션 완료 (A → C → D)** — Essence Q1~Q7 Human 승인 + Q3 discovery (b) 현 `ServiceDemand` 우선순위 유지 (code 수정 없음), 4 신규 통합 시나리오 (S-6 SoC recovery hysteresis / S-7 Critical→Emergency ladder-down / S-8 calibration + stagnation axis 독립 / S-9 BatteryStateBlocksMotion release), `climb` → module-level `converge_to` helper 승격, scenario 5 refactor. workspace 1209 → **1213 tests** (+4). 각 신규 시나리오 10× flake-free. clippy 0 / fmt clean. RV-103-06 Resolved.
- **세션 #051 (2026-04-24, TASK-081A Done — 단일 세션 A→B→C)**: MS-010 Phase 1 **DeviceInfo supertrait 흡수** 완료. TASK-081 umbrella 를 Phase-series 로 분할 (**TASK-081A** 본 세션 / TASK-081B VisionPort+IoMapPort / TASK-081D 크레이트 해체). Essence Q1~Q7 Human 승인. Phase A (scaffolding: TASK-081A/B/D.md 신규 + registry/milestone/state sync) → Phase B (code: `device_info.rs` 신규 + 3 Port supertrait 전환 + 4 Stub impl 분리 + MinimalPort fixture 갱신 + `DeviceInfo` import 3 mod.rs test 모듈) → Phase C (docs sync). edition 2024 trait upcasting 으로 `Box<dyn BmsPort>` → `&dyn DeviceInfo` 자동 cast 확인. `Send + Sync` 는 `DeviceInfo` supertrait 으로 전파. 호출처 (safety_thread / runtime / probe-tests) 는 snapshot (`BatteryStatus` / `ContactorBankStatus`) 경유라 **touch 0**. `cargo test -p probe-device --lib` 254 → **262 passed** (+8 신규 in `device_info::tests`: object safety / 각 Stub 호환성 4건 / trait upcasting / heterogeneous collection / health override). `cargo test --workspace` 1247 → **1255 passed / 0 failed / 2 ignored**. `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings (used_underscore_items 1건 해소 후). `cargo fmt --all -- --check` clean. 다음: TASK-014 / TASK-081B / TASK-107/108 / knowledge_base 인사이트 승격
- **다음**: TASK-014 (PostgreSQL 스키마, MS-003 병렬) / TASK-107 (`ProtectiveStopPort` + `PowerStatePort`) / TASK-108 (Operational 3종) / TASK-081D (probe-device 크레이트 해체 — 081B/C Done 으로 7 slot 모두 4-파일 구조 통일됨) / knowledge_base 인사이트 승격 중 Human 선택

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

| ID | 결정 | 근거 문서 | 날짜 |
|----|------|-----------|------|
| ADR-001 | RobotAdapter Trait dispatch/interrupt 이원 구조 | `adrs/ADR-001_RobotAdapter_Trait_API_Redesign.md` | 2026-03-30 |
| ADR-002 | Capability 동적 HashSet + Well-Known 상수 | `adrs/ADR-002_Capability_Dynamic_Set_Model.md` | 2026-03-30 |
| ADR-003 | Event Log 저장 파이프라인 — File + Redis + TimescaleDB 3계층 | `adrs/ADR-003_EventLog_Storage_Pipeline.md` | 2026-04-03 |
| ADR-004 | Hexagonal Architecture + DDD + Event Sourcing 하이브리드 | `adrs/ADR-004_Hexagonal_Architecture.md` | 2026-04-04 |
| ADR-005 | ISO 3691-4 기반 안전 속도 제한 — factor + absolute cap 이중 제한 | `adrs/ADR-005_Safety_Speed_Limit_ISO3691-4.md` | 2026-04-05 |
| ADR-006 | Robot Port Architecture — 전체 시스템 플러그인 설계 | `adrs/ADR-006_Robot_Port_Architecture.md` | 2026-04-06 |
| ADR-007 | 경로 계획 알고리즘 선택 — Cost-Aware A* 우선, Hybrid A* 후속 | `adrs/ADR-007_Path_Planning_Algorithm_Selection.md` | 2026-04-07 |
| ADR-008 | TraversalGrid Local Costmap 전환 | `adrs/ADR-008_Global_Local_Costmap_Separation.md` | 2026-04-07 |
| ADR-009 | 3-Tier Navigation Architecture | `adrs/ADR-009_Three_Tier_Navigation_Architecture.md` | 2026-04-07 |
| ADR-010 | MPPI 로컬 플래너 알고리즘 선택 (DWA 대체) | `adrs/ADR-010_MPPI_Local_Planner_Selection.md` | 2026-04-08 |
| ADR-011 | LocalizationPort 계약 — PoseQuality 필수 + CovarianceProvider 선택 | `adrs/ADR-011_LocalizationPort_Contract.md` | 2026-04-09 |
| ADR-012 | 2-Layer Device 추상화 — 행동 계약 + 하드웨어 확장 | `adrs/ADR-012_Two_Layer_Device_Abstraction.md` | 2026-04-09 |
| ADR-013 | Port Slot Layout & Directory Convention — 슬롯 단위 룰 + 책임 카테고리 그룹화 | `adrs/ADR-013_Plugin_Architecture_Directory_Layout.md` | 2026-04-10 |
| ADR-014 | Bundle Architecture — robot-bundle/fleet-bundle 빌드/배포 단위 + 이기종 fleet | `adrs/ADR-014_Bundle_Architecture.md` | 2026-04-10 |
| ADR-015 | Fleet Server Internal Architecture — Dual-Loop + Robot Session Actor | `adrs/ADR-015_Fleet_Server_Internal_Architecture.md` | 2026-04-13 |

---

## 최근 변경 파일 / 산출물
> 최근 핵심 변경만 짧게 남기고, 장기 이력은 세션 로그에 누적한다.

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| `core/probe-robot/src/kinematics.rs` (신규) | ForwardKinematics trait + 4 구현체, 편심 오프셋, ICC | TASK-020~023 |
| `core/probe-robot/src/motion.rs` | VelocityShaper, 4사분면 ramp, arrival_speed_limit, apply_arrival_limit | TASK-025~026 |
| `core/probe-robot/src/safety.rs` | SafetySpeedLimit (ISO 3691-4), 4단계 AlarmGrade, 이중 속도 제한 | TASK-027 |
| `core/probe-robot/src/types.rs` | AlarmGrade Emergency/Caution 추가, VelocityCommand scaled/clamped | TASK-027 |
| `core/probe-device/` (신규 크레이트) | 센서 타입 + Port traits + Stubs + MountingPosition, 25 tests | TASK-034, 크레이트 분리 |
| `core/probe-robot/src/types.rs` | 센서 타입 → probe-device re-export | TASK-034 |
| `docs/research/sensor_interface_survey.md` (신규) | 5종 스캐너 + IMU Capability + 센서 상태 관리 리서치 | TASK-034 |
| `core/probe-math/` (신규 크레이트) | angle, coord, distance, geometry, odometry 유틸 | TASK-024 |
| `core/probe-robot/src/port.rs` (신규) | LocalizationPort, NavigationPort, PerceptionPort trait + Stub 3종 | TASK-028 |
| `core/probe-runtime/` (신규 크레이트) | 프로세스 아키텍처: 6스레드 + Supervisor + AsyncBridge | TASK-028 |
| `core/probe-robot/src/traversal.rs` (신규) | TraversalGrid + 3 Layer (Static/Dynamic/Inflation), 19 tests | TASK-029 |
| `core/probe-robot/src/types.rs` | traversal_cost 상수, GridMetadata, ObstaclePoint 추가 | TASK-029 |
| `core/probe-robot/src/astar.rs` (신규) | AStarPlanner, Cost-Aware A* 8방향 탐색, 26 tests | TASK-030 |
| `core/probe-robot/src/smoother.rs` (신규) | PathSmoother, Circular Arc + Iterative Smoothing, 16 tests | TASK-031 |
| `core/probe-robot/src/types.rs` | Pose, RobotVelocity, DoubleSteerMode, DriveMethod, DriveProfile | TASK-020~025 |
| `core/probe-robot/src/motor.rs` | SteeringServo PID, axle_ik, 편심 IK, Mecanum 3축 | TASK-020~023 |
| `core/probe-robot/src/localization.rs` | Exact 원호 적분, 휠 속도 직접 입력 | TASK-020 |
| `core/probe-robot/src/planner.rs` | KinematicsModel 인지, Mecanum lateral, 도착 감속 통합 | TASK-021, 026 |
| `core/probe-robot/src/runtime.rs` | FK+VelocityShaper+SteeringServo tick 파이프라인 | TASK-020~025 |
| `core/probe-tests/src/kinematics_integration.rs` (신규) | 15 통합 테스트 | TASK-020~022 |
| `.cowork/03_design_artifacts/adrs/ADR-013_Plugin_Architecture_Directory_Layout.md` (신규) | 슬롯 단위 룰, C-2 카테고리, 명명/마이그레이션/이전 ADR 관계 | ADR-013 Phase 1 |
| `core/probe-port-localization/`, `probe-port-navigation/`, `probe-port-perception/` (신규 크레이트) | LocalizationPort, NavigationPort, PerceptionPort + I/O 타입 + Stub | ADR-013 Phase 1 |
| `plugins/localizations/probe-localization-reflector/` (이동+rename) | algorithms/probe-localization 에서 이동, package name 변경 | ADR-013 Phase 1 |
| `plugins/navigations/probe-navigation-hierarchical-mppi/` (이동+rename) | algorithms/probe-navigation 에서 이동, Hierarchical MPPI stack | ADR-013 Phase 1 |
| `plugins/perceptions/probe-perception-traversal-grid/` (신규 크레이트) | TraversalGrid 추출, PerceptionPort 영역 | ADR-013 Phase 1 |
| `core/probe-robot/src/odometry.rs` (rename + 정리) | localization.rs → odometry.rs, LocalizationEngine → OdometryEngine, dead field 제거 | ADR-013 Phase 1 (F1-a) |
| `core/probe-robot/src/path_follower.rs` (rename) | planner.rs → path_follower.rs, PathPlanner → PathFollower, doc 갱신 | ADR-013 Phase 1 (F2-a) |
| `core/probe-robot/src/port.rs` (삭제) | trait 들이 별도 core/probe-port-* 로 이동 | ADR-013 Phase 1 |
| `core/probe-robot/src/runtime.rs` | OdometryEngine/PathFollower 적용, RobotRuntime field rename, RobotRuntimeConfig.localization 제거 | ADR-013 Phase 1 |
| `core/probe-runtime/src/{control_thread,process}.rs` | import 경로 갱신 (probe_robot::port → probe_port_*) | ADR-013 Phase 1 |
| 청사진 폴더 (devices/, attachments/, kinematics/, orchestration/, facilities/, builtins/, services/, streams/, interfaces/) + README + .gitkeep | 미래 슬롯 청사진 시각화 | ADR-013 Phase 1 (G) |
| `.cowork/03_design_artifacts/adrs/ADR-004/006/011/012` | amendment box 추가 (옵션 B) | ADR-013 Phase 1 |
| `.cowork/03_design_artifacts/adrs/ADR-014_Bundle_Architecture.md` (신규) | Bundle 빌드 단위, ControlProfile 위치, 이기종 fleet, 옵션 4 | ADR-014 Phase 2 |
| `core/probe-port-control-profile/` (신규 크레이트) | ControlProfile trait + ProfileFamily enum + tests | ADR-014 Phase 2 |
| `bundles/` (신규 디렉토리) | bundle 청사진 + README + .gitkeep | ADR-014 Phase 2 |
| `.cowork/03_design_artifacts/adrs/ADR-006_Robot_Port_Architecture.md` | §3 위에 ADR-014 amendment box 추가 | ADR-014 Phase 2 |
| `.cowork/03_design_artifacts/adrs/ADR-015_Fleet_Server_Internal_Architecture.md` (신규) | Fleet Server 내부 아키텍처: Dual-Loop, Robot Session Actor, Plugin 분리, Host/Client 연동 | ADR-015 |
| `core/probe-filter/` (신규 크레이트) | ScalarFilter trait + Ewma + Lwma + PoseFilter (각도 원형 평균), 33 tests | TASK-039 |
| `core/probe-device/src/bms/{mod,types,port,stub}.rs` (신규 모듈) | BmsPort trait + BmsTelemetry + BmsCapability(11) + BmsProtectionFlags(23) + ChargeState(6) + StubBms + 58 tests | TASK-101 |
| `core/probe-device/src/contactor/{mod,types,port,stub}.rs` (신규 모듈) | ContactorPort trait + ContactorTelemetry + ContactorId(4) + ContactorState(6, Fault trap) + RequestableState + TransitionResult + ContactorCapability(11) + ContactorProtectionFlags(12) + StubContactorBank + ContactorCommandError + StubInjectionError + 83 tests | TASK-102 |
| `core/probe-device/src/error.rs` | ValidationError 에 BMS 4 + Contactor 4 variants 추가 (BMS: ValueOutOfRange/CellCountMismatch/MissingCapabilityField/DerivedVoltageInconsistent, Contactor: ValueOutOfRange/DuplicateId/SnapshotMissingId/CapabilityFieldMissing) | TASK-101+102 |
| `core/probe-device/src/lib.rs` | bms + contactor 모듈 등록 | TASK-101+102 |
| `.cowork/03_design_artifacts/adrs/ADR-013_Plugin_Architecture_Directory_Layout.md` | Amendment 2026-04-18 — device 카테고리 Port 슬롯은 신규 크레이트 신설 X, `probe-device::{slot}` 모듈로 시작 (BMS + Contactor 두 사례) | ADR-013 amend |
| `core/probe-math/src/angle.rs` | clippy `manual_range_contains` 수정 (`(0.0..2.0*PI).contains(&a)`) | clippy F1 |
| `plugins/localizations/probe-localization-reflector/src/reflector_detector.rs` | clippy `neg_cmp_on_partial_ord` 수정 (NaN 가드 의도 보존: `is_finite() && > 0.0`) | clippy F2 |
| `plugins/navigations/probe-navigation-hierarchical-mppi/src/mppi.rs` | clippy `needless_range_loop` 수정 (`weights.iter().enumerate().take(k)`) | clippy F3 |
| `core/probe-runtime/src/control_thread.rs` | clippy `collapsible_if` 수정 (edition 2024 let-chain `if let ... && let ...`) | clippy F4 |
| `core/probe-device/src/bms/{types,stub,mod}.rs` | BmsTelemetry DCL/CCL Option<f32> 필드 + `CURRENT_LIMIT_REPORTING` capability (12개째) + validate/validate_for_capabilities 연동 + idle_frame 기본값 + 8 신규 tests | TASK-103 Step 2 (TASK-101 amendment) |
| `core/probe-robot/src/snapshot.rs` (신규) | BatteryStatus + ContactorBankStatus — safety 측 lean DTO, From<&BmsTelemetry/ContactorTelemetry>, 15 tests | TASK-103 Step 3 |
| `core/probe-robot/src/health.rs` (신규) | HealthDemand + ChargeDemand/ThermalDemand/ServiceDemand (3축 각 4단계, Ord, Serialize), union() pointwise max, 4 tests | TASK-103 Step 3 |
| `core/probe-robot/src/envelope.rs` (신규) | MotionEnvelope (linear/angular accel + velocity_factor), UNRESTRICTED/FULL_STOP 상수, min() NaN fail-safe, 5 tests | TASK-103 Step 3 |
| `core/probe-robot/src/mapping.rs` (신규) | bms_protection_to_grade + contactor_protection_to_grade + contactor_state_to_grade + check_interlocks (3 rules) + InterlockViolation enum, 30 tests | TASK-103 Step 3 |
| `core/probe-robot/src/power_envelope.rs` (신규) | DerateTable (SoC×Temp lookup) + PowerEnvelope (DCL-first / table fallback) + PowerEnvelopeConfig, 기본값 AMR 1C 가정, 18 tests | TASK-103 Step 4 |
| `core/probe-robot/src/charge_progress.rs` (신규) | ChargeProgressMonitor stateful + ChargeProgressFault (SocStagnant/NoCurrentFlow) + 95% CV suppress + Inactive/Tracking 상태 머신, 14 tests | TASK-103 Step 5 |
| `core/probe-robot/src/lib.rs` | 6 신규 모듈 등록 + re-export | TASK-103 Step 3~5 |
| `core/probe-robot/src/safety.rs` | SafetyMonitor 시그니처 교체 (`check(&BatteryStatus, &ContactorBankStatus, estop_active)`), SocBand hysteresis, worst-wins 집계 (BMS/Contactor flag + weld + interlocks + estop), set_battery_thresholds 시 band latch 리셋, +16 tests | TASK-103 Step 6 |
| `core/probe-robot/src/runtime.rs` | `battery_status()` 헬퍼 신설 + `safety.check` 2 호출점 시그니처 갱신 (ContactorBankStatus::UNKNOWN, estop=false) | TASK-103 Step 6 |
| `core/probe-runtime/src/safety_thread.rs` | `battery_status_from_scalar()` 헬퍼 신설 + `monitor.check` 시그니처 갱신 (estop 파라미터 전달 방식으로 `activate_estop/clear_estop` 미러링 제거 — `SafetyInputs` 단일 소스 원칙) | TASK-103 Step 6 |
| `core/probe-robot/src/power_envelope.rs` | Step 4 잔여 clippy `manual_range_contains` 4건 cleanup (`!(-10.0..=60.0).contains(&t)` 등) | TASK-103 Step 6 cleanup |
| `core/probe-robot/src/mapping.rs` | `check_interlocks` 의 `BatteryStateBlocksMotion` 룰을 `PreCharging \| Balancing \| Fault` 로 축소 (`Charging` 제외 — 회생 제동 허용). `InterlockViolation` / `check_interlocks` doc 에 rationale 추가. 신규 테스트 3건 | TASK-103 Step 7 (리스크 1) |
| `core/probe-robot/src/safety.rs` | `set_battery_thresholds` 에 band-width validation 2건 (`caution - warning ≥ 0.03`, `caution + 0.03 ≤ 1.0`). `check()` doc 에 `&mut self` 부작용 (SoC band latch 전진) 명시. 테스트 2건 | TASK-103 Step 7 (리스크 3 + 5) |
| `core/probe-robot/src/snapshot.rs` | `BatteryStatus` doc 에 단일 팩 aggregated view + 멀티팩/hot-swap 확장 여지 메모 (MS-009 / MS-010 후속) | TASK-103 Step 7 |
| `core/probe-robot/src/health.rs` | `HealthDemand::from_signals()` + `SocThresholds` + `ChargeDemand::from_soc` + `ThermalDemand::from_battery` + `ServiceDemand::from_signals`. NaN/Inf → 각 축 최악 분류, THERMAL_RUNAWAY 는 ThermalDemand::Evacuate 로만 라우팅 (ServiceDemand 제외). 20 신규 tests | TASK-103 Step 7 |
| `core/probe-robot/src/charge_progress.rs` | `ChargeProgressFault::grade()` 헬퍼 — 두 variant 모두 `AlarmGrade::Warning` 고정 (worst-wins 집계용) | TASK-103 Step 7 |
| `core/probe-robot/src/lib.rs` | `SocThresholds` + `BmsProtectionFlags` / `ChargeState` / `ContactorState` re-export | TASK-103 Step 7 |
| `core/probe-runtime/src/thread.rs` | `SharedHealthState` 신설 — `Mutex<MotionEnvelope>` + `Mutex<HealthDemand>`, setter/getter, `Clone`, `Default`. 3 신규 tests | TASK-103 Step 7 |
| `core/probe-runtime/src/safety_thread.rs` | `SafetyInputs` 에 `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` 필드 + snapshot API. `SafetyThreadConfig` 에 `power_envelope` / `charge_progress` / `soc_thresholds` 추가. `safety_loop` 에서 3 monitor 구동 + worst-wins alarm + demand 조립. `SafetyThreadHandle` 에 `health_state` + `motion_envelope()` / `health_demand()` accessor. panic 가드 `FULL_STOP` envelope 추가. 기존 `battery_status_from_scalar` 통합. 7 신규 tests | TASK-103 Step 7 |
| `.cowork/04_implementation/tasks/TASK-103.md` (신규) | 전체 essence 결정 Q1~Q9 + 10단계 구현 계획 + 산출물 리스트 | TASK-103 Step 1 |
| `.cowork/04_implementation/task_registry.md` + `milestones/MS-004_Robot_Control_Enrichment.md` | TASK-103 제목 갱신 (Safety Degrade + Health Demand 구조 명시) | TASK-103 Step 1 |
| `core/probe-robot/src/motion.rs` | `shape_with_envelope(target, envelope, dt)` 신규. `shape()` 는 `shape_with_envelope(UNRESTRICTED)` delegate. accel cap = profile × envelope min, decel 은 profile 유지 (브레이크 무게), velocity_factor 가 target scale + max-speed clamp 이중 적용, 매 tick stale accel 상태 clamp, dead-zone `min` 을 effective `max` 로 clip (clamp_speed debug_assert 회피). `sanitize_accel_cap` / `sanitize_velocity_factor` 헬퍼. 17 신규 tests | TASK-103 Step 8 |
| `core/probe-robot/src/runtime.rs` | `tick_with_envelope(delta_ms, envelope)` 신규. `tick(delta_ms)` 는 UNRESTRICTED delegate. Navigating 분기의 `shaper.shape` → `shaper.shape_with_envelope`. Emergency/Critical short-circuit 은 envelope 과 독립 (early-return 보존). 5 신규 tests | TASK-103 Step 8 |
| `core/probe-runtime/src/control_thread.rs` | `spawn(...)` 시그니처에 `health_state: SharedHealthState` 파라미터 추가. `control_loop` 가 매 tick `health_state.envelope()` 읽어 `runtime.tick_with_envelope` 에 전달. 기존 spawn 테스트 3건 업데이트 + `envelope_flows_into_control_loop` smoke test (FULL_STOP envelope → PositionUpdated.velocity=0). control_loop 섹션 넘버 4~7 → 5~8 정리 | TASK-103 Step 8 |
| `core/probe-runtime/src/process.rs` | `RobotProcess::spawn` 이 `safety_handle.health_state.clone()` 을 `control_thread::spawn` 에 전달 | TASK-103 Step 8 |
| `core/probe-tests/src/safety_bms_integration.rs` (신규) | 4 cross-crate 통합 시나리오 (battery drain / charge stagnation / charge contactor Closed / ThermalRunaway). `SafetyTestRig` Drop 기반 shutdown/join 자동화, `wait_until` 폴링 (2ms × 200ms 예산), `ChargeProgressMonitor` 의 synthetic `timestamp_ms` now-source 를 활용해 5분 stagnation window 를 2 tick 재생, baseline `max_linear_accel` finite pin 으로 초기 UNRESTRICTED trap 해소. 10× flake-free. | TASK-103 Step 9 |
| `core/probe-tests/Cargo.toml` | `probe-device` + `probe-runtime` dev-dep 추가 (통합 시나리오가 `SafetyInputs` snapshot 채널 + `ChargeState`/`ContactorState`/`BmsProtectionFlags` enum 을 사용) | TASK-103 Step 9 |
| `core/probe-tests/src/lib.rs` | `safety_bms_integration` 모듈 등록 | TASK-103 Step 9 |
| `core/probe-device/src/types.rs` | 5x `# Errors` 섹션 추가 — `LaserScan2D/PointCloud3D/DepthImage/ScanData::validate` + `ImuData::validate_for_capabilities` | TASK-123C |
| `core/probe-device/src/sensor.rs` | `mounting_position_origin` 테스트에 `#[allow(clippy::float_cmp)]` + bit-exact sentinel RATIONALE | TASK-123C |
| `core/probe-math/src/transform.rs` | `Quaternion::new` 에 `#[allow(clippy::many_single_char_names)]` + Hamilton 관례 RATIONALE, `to_euler` 에 `#[allow(clippy::similar_names)]` + ZYX Euler 공식 관례 RATIONALE | TASK-123C |
| `core/probe-math/src/odometry.rs` | `inverse_odometry_zero_dt` 테스트에 `#[allow(clippy::float_cmp)]` + `if dt.abs() < DT_EPSILON { return (0.0,0.0,0.0); }` short-circuit sentinel RATIONALE | TASK-123C |
| `core/probe-robot/src/transform.rs` | `ancestors` 의 `const MAX_DEPTH` 를 let 위로 이동 (items_after_statements) | TASK-123D |
| `core/probe-robot/src/safety.rs` | `set_battery_thresholds` doc 에 `# Errors` 섹션 추가 + `speed_limit_none_no_restriction` test 에 pass-through sentinel `#[allow]` | TASK-123D |
| `core/probe-robot/src/kinematics.rs` | `impl ForwardKinematics for DoubleSteerFK::forward` 에 `#[allow(clippy::similar_names)]` + quadsteer 도메인 RATIONALE | TASK-123D |
| `core/probe-robot/src/motor.rs` | `compute_single_steer` 에 `#[allow(clippy::many_single_char_names)]` + bicycle-model IK RATIONALE, `max_steer_angle` 에 `#[allow(clippy::unused_self)]` + 향후 per-robot 확장 doc, 3개 readiness 테스트에 sentinel `#[allow]` + RATIONALE | TASK-123D |
| `core/probe-robot/src/motion.rs` | `shape_with_envelope` 에 `#[allow(clippy::too_many_lines)]` + 3축×2모드 pipeline RATIONALE, `min_speed_dead_zone` / `scurve_stop_resets_acceleration` / `sanitize_accel_cap_behaviour` / `sanitize_velocity_factor_behaviour` 4 tests 에 sentinel `#[allow]` + RATIONALE | TASK-123D |
| `core/probe-robot/src/envelope.rs` | `min_coerces_nan_inputs_to_zero` 테스트에 sentinel `#[allow]` + NaN fail-safe RATIONALE | TASK-123D |
| `core/probe-robot/src/runtime.rs` | battery drain 계산에 SAFETY + `#[allow(clippy::cast_precision_loss)]` (u64→f64, delta_ms bound), `config_builder` 테스트에 pass-through sentinel `#[allow]` | TASK-123D |
| `core/probe-robot/src/types.rs` | `world_to_grid` 에 `is_finite()` 가드 추가 + SAFETY + `#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]`, `grid_to_world` 에 SAFETY + `#[allow(clippy::cast_precision_loss, clippy::similar_names)]` + `gx_f/gy_f` 도메인 대응 RATIONALE, `velocity_command_zero` 테스트에 sentinel `#[allow]` | TASK-123D |
| `core/probe-robot/src/odometry.rs` | `curved_path_exact_integration` test literal cast SAFETY + `#[allow]`, `initial_position` / `reset_position` 2 tests 에 생성자/reset pass-through sentinel `#[allow]` + RATIONALE | TASK-123D |
| `core/probe-robot/src/path_follower.rs` | `advance_on_arrival` 에 `Waypoint::new` literal sentinel 블록 `#[allow]`, `differential_ignores_lateral` 에 architectural contract (differential → lateral `0.0`) 블록 `#[allow]` | TASK-123D |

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
- `templates/`, `imported_context/`, 오래된 세션 로그는 기본적으로 로드하지 않는다.
- `cowork.md`, `session_protocol.md` 등 규칙 문서는 첫 세션 숙지 후 필요할 때만 관련 섹션을 참조한다.
- imported context는 필요한 사실을 추출해 기준 문서에 반영한 뒤 보조 근거로만 활용한다.

### 권장 로딩 순서

1. `project_state.md` -> `deliverable_plan.md`
2. `members/<이름>/workspace/my_state.md` + 최신 세션 로그
3. 현재 Phase 관련 목록 문서 / 기준 본문
4. 필요한 상세 문서 (`INT-*`, `MS-*`, `TASK-*`, `ADR-*`)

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
