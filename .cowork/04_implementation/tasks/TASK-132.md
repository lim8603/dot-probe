# TASK-132 — probe-device-gamepad (gilrs 게임패드 드라이버)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-132 |
| 관련 Milestone | MS-010 (Phase 1, Teleop ②) |
| 관련 ADR | ADR-018 ② |
| 담당 | Forge |
| 상태 | **Done (2026-06-16 #063)** |
| 의존 | TASK-131 (Done) |

---

## 개요

Xbox/PlayStation/Switch 등 표준 게임패드를 `JoystickPort` 로 노출하는 **보편** 드라이버. gilrs 가 벤더 차이를 SDL 표준 레이아웃으로 정규화하므로 모델당 재작성 불필요.

## 산출물

`plugins/devices/joysticks/probe-device-gamepad` (신규 크레이트, workspace member 추가):

- `mapping.rs` (순수, 테스트 가능): `GamepadConfig{deadzone, enable_button}` + `map_button(gilrs::Button)→Option<u8>` + `apply_deadzone` + `GamepadReader` trait + `build_state(reader, config, seq)→JoystickState`. `GamepadReader` 추상화로 실 하드웨어 없이 단위 테스트.
- `driver.rs`: `GamepadDriver` (DeviceInfo/JoystickPort/DeviceDriver/Connectable). `connect`에서 `Gilrs::new()` 생성(joystick 스레드에서). deadman = `enable_button` 홀드 (기본 RB).
- `lib.rs`: re-export + Send 검증 테스트.

## 설계 메모

- **gilrs::Gilrs 는 Send 이지만 !Sync** (내부 `mpsc::Receiver`). `DeviceInfo: Send + Sync` 충족 위해 `Option<Mutex<Gilrs>>` 래핑 — `read(&mut self)`는 `get_mut()`로 락 없이 접근.
- gilrs 0.11.2 (workspace 외 직접 의존). 무거운 HID SDK 격리 = 별도 크레이트 (ADR-016 R4 승격 사례).

## 검증
- 7 tests (6 unit + 1 doctest), clippy 0, fmt clean. workspace build 통과.
