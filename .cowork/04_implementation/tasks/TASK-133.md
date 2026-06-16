# TASK-133 — TeleopBinding (모델별 입력 바인딩 프로파일)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-133 |
| 관련 Milestone | MS-010 (Phase 1, Teleop ③) |
| 관련 ADR | ADR-018 ③ |
| 담당 | Forge |
| 상태 | **Done (2026-06-16 #063)** |
| 의존 | TASK-131 (Done) |

---

## 개요

"매번 달랐던" 매핑(키네마틱스 × 어태치먼트)을 **데이터(config)**로 집약하는 계층. 원시 `JoystickState` → 정규화 drive 명령 + 어태치먼트 액션.

## 산출물

`core/probe-runtime/src/teleop.rs` (신규 모듈) + serde 의존 추가:

- `TeleopBinding{ kinematics, drive, buttons }` — serde Deserialize (ModelConfig.toml 섹션).
- `KinematicsKind{Differential, Omni, Ackermann}` — `has_lateral()` (omni만 true).
- `AxisBinding{ source, scale, invert }` + `AxisSource`(left/right stick x/y, triggers) — `sample(state)` clamp `[-1,1]`.
- `DriveBinding{ longitudinal, lateral, yaw, throttle: Option<AxisBinding> }`.
- `ButtonAction{ button, action }` + `AttachmentAction{ LiftUp/LiftDown/ConveyorForward/ConveyorReverse/Custom }`.
- `apply(&JoystickState) → TeleopCommand{ drive, actions, active }`.
  - **deadman 해제 → NEUTRAL** (control fail-safe 이중화).
  - **비-omni 키네마틱스는 lateral 강제 0** (바인딩 있어도 무시) — "differential 은 lateral 없음" 현장 규칙 인코딩.
- 프리셋: `differential_default()` / `omni_default()`.

## 범위 경계

정규화 drive → 실제 속도 변환(KinematicsModel + max speed)과 auto/manual 중재는 **control 통합** 시 TeleopCommand 를 소비하는 쪽에서 (후속).

## 검증
- 6 tests (deadman→neutral / differential lateral 무시 / omni lateral / invert·scale / button action / toml 역직렬화). clippy 0, fmt clean.
