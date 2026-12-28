# TASK-109 — ValveControllerPort (유압 비례 밸브, Layer 2 actuator)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-109 |
| 관련 Milestone | MS-010 (Phase 2) |
| 관련 ADR | ADR-006 §1.3, ADR-012 Layer 2, ADR-016 R2 |
| 담당 | Forge |
| 상태 | **Done (2026-06-16 #063)** |
| 의존 | TASK-084 (Done) |

---

## 개요

Direct-control 유압 어태치먼트(유압 LiftPort 등) 내부에서 쓰는 **Layer 2 액추에이터** 포트. 비례 밸브 = 솔레노이드 전류로 구동되는 SetPoint(개도/flow), 전류·압력 피드백으로 모니터링. CAN 기반(HAWE) 드라이버는 `plugins/devices/attachments/` 후속.

HAWE 비례 밸브 컨트롤러 대조: SetPoint(전류 구동) + MeasuredCurrent + Pressure 피드백 구조 반영.

## 산출물

`ports/probe-attachment/src/valve.rs`:
- `ValveControllerPort: DeviceInfo` — `set_setpoint(f64)`(비례, [0,1] 또는 BIDIRECTIONAL 시 [-1,1]) / `setpoint()` / `measured_current_a()` / `pressure_bar()`.
- `ValveControllerCapability { CURRENT_FEEDBACK, PRESSURE_FEEDBACK, BIDIRECTIONAL }`.
- `StubValveController` (setpoint 클램프, non-finite 거부, fault 시 명령 차단 + health Error, 피드백 capability 게이팅).
- 6 tests.

## 설계 메모

- **AttachmentPort 가 아님** — 밸브 컨트롤러는 어태치먼트 *내부* 액추에이터(Layer 2)라 fleet/teleop 에 노출 안 됨. `DeviceInfo` 만 상속.
- setpoint: non-finite → `AttachmentError::OutOfRange`, 유한값은 범위 클램프. fault → `AttachmentError::Hardware`.

## 검증
- probe-attachment 14 → **20 tests (+6)**, workspace → **1496 tests**, clippy 0, fmt clean.

## 후속
- 실 드라이버: `plugins/devices/attachments/probe-attachment-lift-hydraulic` (HAWE CAN) — 유압 LiftPort 구현이 ValveControllerPort 를 내부 사용.
