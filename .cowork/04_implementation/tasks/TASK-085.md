# TASK-085 — ControlRuntime\<T\> 일반화 (제네릭 골격 + AttachmentProfile 서브런타임)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-085 |
| 관련 Milestone | MS-010 (Phase 2) |
| 관련 ADR | ADR-006 §3 (ControlRuntime\<T\>), ADR-014 (ControlProfile 위치/구조), ADR-016 R4, ADR-018 Amendment(인터록) |
| 담당 | Forge |
| 상태 | **Done (2026-06-24 #064)** |
| 의존 | TASK-084 (Done, AttachmentPort), TASK-028 (프로세스 아키텍처) |
| 후속 | MS-009 (mobile ControlThread → ControlRuntime\<MobileProfile\> 통합, robot-bundle) |

---

## 개요

ADR-006 §3 의 `ControlRuntime<T: ControlProfile>` 공통 제어 골격을 도입한다. 이동체와 Direct-Control 어태치먼트가 동일 제어 구조(상태머신 + 모션 + 안전 + 디바이스 바인딩)를 공유한다는 관찰을 코드로 구현하되, **완전 통합(mobile 재작성)은 MS-009 로 연기**하고 이번 세션은 **제네릭 골격 + 첫 구체 인스턴스(AttachmentProfile Direct-Control 서브런타임)** 까지 구현한다.

## Essence (Human 승인, 2026-06-24 #064)

| Q | 결정 |
|---|------|
| Q1 범위 | **골격 + AttachmentProfile 구현** — 제네릭 `ControlRuntime<P>` 골격 + Direct-Control 어태치먼트 서브런타임. 기존 mobile ControlThread 는 `MobileProfile` 레퍼런스로 문서화만(재작성 X) → 회귀 위험 0 |
| Q2 실행 모델 | **tokio task** — ADR-006 §2 다이어그램이 `AttachmentRuntime` 을 tokio 태스크 풀에 배치. RT 전용 스레드 3개(Safety/Control/Joystick) 고정 유지 |
| Q3 위치 | `core/probe-runtime/src/{control_runtime,attachment_runtime}.rs` |
| Q4 ControlProfile 확장 | **확장 안 함** — `name()`+`family()` 최소 유지(ADR-014). 구체 바인딩은 런타임/액추에이터가 보유. trait 확장은 MS-009 bundle 로 위임 |
| Q5 제네릭 상태머신 | `RuntimeMode { Idle, Active, Holding, Error, EStop }` — Error/EStop fail-safe(어디서든 도달, clear 로만 탈출), 운영 3-모드 자유 전이. `AttachmentState` 와 매핑 |
| Q6 제어 대상 | `DirectActuator` seam(AttachmentAction → 구체 포트 매핑) + `LiftActuator` 레퍼런스. 실 PID/밸브는 Stub 테스트, 실드라이버는 후속 |
| Q7 커밋 | Phase별 feat + docs 페어 |

## 산출물

**`core/probe-runtime/src/control_runtime.rs`** (Phase A, 제네릭 골격):
- `RuntimeMode { Idle, Active, Holding, Error, EStop }` + `is_operational()` + u8 wire(fail-safe→EStop) + Display.
- `ControlRuntime<P: ControlProfile>` — profile 보유 + `RuntimeMode` 상태머신 + `transition()`(가드: fail-safe 항상 도달, clear 로만 탈출, 운영 모드 자유 전이) + `emergency_stop()`/`fault()`/`clear()`. 7 tests.
- mobile ControlThread/RobotRuntime 가 `ControlRuntime<MobileProfile>` 의 de-facto 레퍼런스임을 doc 명시(통합은 MS-009).

**`core/probe-runtime/src/attachment_runtime.rs`** (Phase B, AttachmentProfile 서브런타임):
- `AttachmentProfile`(impl `ControlProfile`, family=Attachment, attachment_type 보유).
- `DirectActuator` trait — **디바이스 바인딩 seam**: `AttachmentAction` → 구체 포트 매핑 + `snapshot()`(인터록 신호). `Send`.
- `LiftActuator<L: LiftPort + Send>` — 레퍼런스 어댑터(유압 리프트 = 정통 Direct-Control). conveyor/gripper 는 동형, 드라이버 등장 시 추가.
- `AttachmentCommand { Action, Cancel, EmergencyStop, Clear }`.
- `AttachmentRuntime` — `ControlRuntime<AttachmentProfile>` + actuator 보유. `handle(cmd, interlock)`: 운영 가드 → `TeleopInterlock::action_permitted` veto → actuator.apply → `sync_mode`. EStop 래칭/Clear. 순수·동기 → 완전 단위 테스트.
- `SharedRuntimeMode`(Arc<AtomicU8>) + `AttachmentRuntimeConfig` + `AttachmentRuntimeHandle`(mode/heartbeat/send/async join).
- `spawn(...)` → **tokio task** 루프(명령 drain → handle → sync_mode → publish → sleep, shutdown 시 safe rest). 9 tests.

**`core/probe-runtime/src/process.rs`** (Phase C, RobotProcess 통합):
- `attachment_handles: Vec<AttachmentRuntimeHandle>` + `attach_attachment_runtime(runtime, interlock, config)` post-spawn(joystick 패턴 미러, 다중 어태치먼트 허용) + `attachment_handles()` accessor.
- shutdown 순서: device → **attachment(safe rest)** → joystick → supervisor → control → safety. Drop warn 편입. 1 통합 test.

## 검증
- `cargo test -p probe-runtime -p probe-attachment`: probe-runtime 91 + probe-attachment 20, 0 failed.
- workspace 1496 → **1512 tests (+16)**, 0 failed (`$env:PROTOC`).
- clippy 0(신규, match_same_arms 병합 해소), fmt clean.

## 범위 밖 (명시)
- mobile ControlThread 의 `ControlRuntime<MobileProfile>` 통합 → **MS-009** (kinematics bundle 등장 시점, 고churn 회귀 방지).
- 실 유압/전동/컨베이어/그리퍼 드라이버 → `plugins/devices/attachments/` 후속.
- `ManipulatorProfile` 구현 → MS-009.
- 크로스-어태치먼트 whole-robot 인터록 주입(다른 어태치먼트 상태 의존) → control 통합 시 whole-robot `AttachmentSnapshot` 빌드와 함께.

## 후속
- control 통합: AttachmentPort 질의 → whole-robot `AttachmentSnapshot` → `AttachmentInterlock` 을 `attach_attachment_runtime` 의 interlock 으로 주입 + `TeleopCommand.actions` → `AttachmentCommand::Action` 라우팅.
- conveyor/gripper `DirectActuator` 어댑터(드라이버 등장 시).
