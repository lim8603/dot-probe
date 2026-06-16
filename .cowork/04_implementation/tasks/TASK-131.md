# TASK-131 — JoyAxes amendment: 차량 의미축 → 원시 게임패드 축

| 항목 | 내용 |
|------|------|
| Task ID | TASK-131 |
| 관련 Milestone | MS-010 (Phase 1, Teleop ①) |
| 관련 ADR | ADR-018 ① |
| 담당 | Forge |
| 상태 | **Done (2026-06-16 #063)** |
| 의존 | TASK-083 (Done) |

---

## 개요

TASK-083 의 `JoyAxes{longitudinal,lateral,yaw,throttle}`(차량 의미축)는 바인딩을 디바이스 포트에 미리 박은 것 — 매핑이 키네마틱스×어태치먼트마다 다르다는 ADR-018 결정과 충돌. 포트를 **원시 입력**으로 환원한다.

## 변경

- `JoystickState` = `{ left_stick: JoyStick, right_stick: JoyStick, triggers: JoyTriggers, buttons: JoyButtons, deadman: bool, seq: u64 }`.
- `JoyStick{x,y}` (`[-1,1]`, +up/+right, NaN→0 sanitize) + `JoyTriggers{left,right}` (`[0,1]`).
- `button` 모듈 — 표준 게임패드 버튼 인덱스 상수 (SDL/W3C: SOUTH=0 … GUIDE=16). Xbox/PS 동일 인덱스.
- `JoyButtons` u32 비트셋 유지.
- 전 참조 갱신: stub.rs / mod.rs 테스트 / joystick_thread.rs 테스트 / process.rs 테스트.
- **JoystickThread staleness/deadman fail-safe 불변** (축 표현과 무관).

## 검증
- probe-device 434 tests, probe-runtime 63 tests, clippy 0, fmt clean. float_cmp literal pass-through 는 fn-level `#[allow]`+RATIONALE.
