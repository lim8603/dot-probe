# TASK-084 — Attachment Ports 정의 (AttachmentPort + Lift/Conveyor/Gripper/Manipulator + AttachmentState)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-084 |
| 관련 Milestone | MS-010 (Phase 2) |
| 관련 ADR | ADR-006 §1.3 (Attachment Port), ADR-016 R2(ports/)/R4, ADR-018 Amendment(인터록) |
| 담당 | Forge |
| 상태 | **Done (2026-06-16 #063)** |
| 의존 | TASK-081 §A (Done, DeviceInfo) |
| D2 결정 | **신규 크레이트 `ports/probe-attachment`** (Human 승인) — 어태치먼트 = device와 별개 도메인 |

---

## 개요

로봇에 탑재되는 어태치먼트(컨베이어/리프트/그리퍼/협동로봇) Port 계약. **trait + 타입 + Stub + 테스트**만. 실 드라이버(plugins/devices/attachments, TASK-109+)·서브 런타임(TASK-085)은 후속.

## Essence (Human 승인, 2026-06-16 #063)

| Q | 결정 |
|---|------|
| Q1 공통 계약 | `AttachmentPort: DeviceInfo` — `attachment_type()`/`state()`/`control_mode()`/`cancel()` |
| Q2 하위 포트 | Lift(Up/Down + `is_up_complete`/`is_down_complete`/height) · Conveyor(Forward/Reverse + `is_loaded`) · Gripper(Grip/Release + `is_gripped`/`is_released`) · Manipulator(run_program, Command 위임) |
| Q3 AttachmentState | `{ Idle, Working, Holding, Error }` |
| Q4 제어 모드 | `ControlMode { Direct, Command }` |
| Q5 DeviceInfo | `AttachmentPort: DeviceInfo` 통일 |
| Q6 인터록 | LiftPort/GripperPort/ConveyorPort 상태질의가 안전 인터록 신호 → `AttachmentInterlock`(probe-runtime, ADR-018 인터록 seam 완성) |
| Q7 GripperPort | **포함(4종)** — Grip/Release 가 독립 조작이고 인터록에 `is_gripped` 가 필요 (Human 승인) |

## 산출물

**신규 크레이트 `ports/probe-attachment`** (workspace member):
- `types.rs` — AttachmentType / AttachmentState / ControlMode / AttachmentError.
- `attachment.rs` — `AttachmentPort: DeviceInfo` 공통 trait.
- `lift.rs` / `conveyor.rs` / `gripper.rs` / `manipulator.rs` — 포트 trait + Motion enum + Capability + Stub + 테스트.
- `lib.rs` — re-export. 14 tests.

**probe-runtime `teleop_interlock.rs`** (신규):
- `AttachmentSnapshot{ at_port_with_load, lift_up_complete, lift_down_complete, gripped }` + `AttachmentInterlock` (impl `TeleopInterlock`).
- **현장 인터록 규칙** 구현: 포트에서 적재 시 Lift Up 완료 + Gripper grip 전 이동 금지(drive veto), 그립 중 Lift 제어 금지(action veto). TeleopBinding 통합 E2E 테스트 포함. 4 tests.
- → **ADR-018 Amendment 의 인터록 seam 을 실제 규칙으로 완성**. 구체 snapshot 은 control 통합 시 AttachmentPort 질의로 빌드.

## 검증
- workspace 1472 → **1490 tests (+18)**, clippy 0(신규), fmt clean, 전체 build 통과.

## 후속
- 실 드라이버: `plugins/devices/attachments/` (TASK-109 ValveControllerPort 등).
- 서브 런타임: ControlRuntime\<AttachmentProfile\> (TASK-085).
- control 통합: AttachmentPort 질의 → AttachmentSnapshot → AttachmentInterlock 주입 + TeleopCommand AttachmentAction → AttachmentPort 라우팅.
