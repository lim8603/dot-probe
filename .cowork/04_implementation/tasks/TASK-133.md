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

## Amendment 2026-06-16 (#063) — 2-모드 상호배타 안전 게이팅 + 인터록 (ADR-018 Amendment)

현장 안전모델(ISO 3691-4 hold-to-run + 모드 배타) 대조로 단일 deadman 이 미충족임을 발견 → 2-모드로 재작성:

- `TeleopMode{Idle, Drive, Attachment}` — `drive_enable`(기본 L1) / `attachment_enable`(기본 R1).
- **모드 해석**: R1 → Attachment(우선), 아니고 L1 → Drive, 아니면 Idle (= `L1 && !R1` 주행).
- Drive: 스틱→drive, 어태치먼트 액션 없음. yaw 기본 `invert=true`(우향 스틱 = 우회전이 되도록 `-ThumbRX`).
- Attachment: drive 강제 0, 버튼→액션. 주행/어태치먼트 동시 불가.
- **`TeleopInterlock` trait + `PermissiveInterlock`** — `apply_with_interlock` 가 (a) 주행 (b) 개별 액션을 veto(사유). 구체 조건(Lift Up 완료/Gripper grip)은 **Phase 2 AttachmentPort 상태 바인딩**.
- `TeleopCommand` 에 `mode` + `blocked`(veto 사유, 운영자 피드백) 추가. `AttachmentAction` 에 `Grip`/`Release` 추가.
- 근거: ISO 3691-4 hold-to-run + ISO 12100 위험저감(한 번에 하나의 위험동작) + IEC 60204-1 enabling device.
- 게임패드 드라이버 `GamepadConfig.enable_buttons`(다중, 기본 [L1,R1]) → deadman = any held.

## 검증
- 8 tests (idle→neutral / 주행 L1&&!R1 배타 / lateral 키네마틱스 / 인터록 drive veto / 인터록 액션 skip / toml enable_buttons / default 등). clippy 0, fmt clean. workspace 1472 tests.
