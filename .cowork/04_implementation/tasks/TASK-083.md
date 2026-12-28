# TASK-083 — JoystickThread RT 스레드 + JoystickPort

| 항목 | 내용 |
|------|------|
| Task ID | TASK-083 |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-06-16 #063)** |
| 의존 | TASK-081 §A (Done), TASK-082 (Done, Connectable/DeviceDriver), TASK-028 (Done) |
| 시작일 | 2026-06-16 |
| 완료일 | 2026-06-16 |
| 참조 세션 | #063 (단일 세션 A→B→C→D) |
| 참조 ADR | ADR-006 §1.2/§2 (JoystickPort = 전용 RT 스레드), ADR-016 R4 (probe-device 단일 크레이트) |

---

## 개요

수동 조작(joystick) 입력을 전용 RT OS 스레드(10ms)로 수집하는 인프라.

- **JoystickPort**: 수동 입력 device 포트 (`: DeviceInfo`, 13번째 device 포트)
- **JoystickThread**: 전용 `std::thread` RT 스레드(10ms), staleness/deadman fail-safe
- **SharedJoystickState**: 최신 입력 스냅샷 발행 (Mutex-guarded Copy, SharedHealthState 선례)

실제 USB HID/serial 드라이버는 `plugins/devices/` + TASK-086 위임. 본 TASK는 Stub 으로 검증.

---

## Essence (Human 승인, 2026-06-16 #063)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1 데이터 모델** | `JoystickState { axes: JoyAxes, buttons: JoyButtons(bitflags), deadman: bool, seq: u64 }`. `JoyAxes { longitudinal, lateral, yaw, throttle: f64 [-1,1] }` 고정 필드 Copy struct | AGV 수동주행은 축 고정. Copy 소형 struct 가 RT 핫패스 적합 |
| **Q2 출력 채널** | `SharedJoystickState` — Mutex-guarded Copy 스냅샷. 소비자(Control 중재)는 후속 | 발행/구독 분리, RT 스레드가 control 블로킹 안 함 |
| **Q3 Deadman/staleness fail-safe** | **Staleness(>N tick) 또는 deadman 해제 → 중립(zero) + active=false 발행**. 둘 중 하나라도 충족 시 정지 | 수동조작 입력의 안전 본질 — 끊김이 명령 latch 로 폭주 금지 |
| **Q4 Connectable lifecycle** | 스레드는 `J: JoystickPort + Connectable` 제네릭. TASK-082 Connectable(connect/disconnect/reset) 재사용, loop 는 전용 `std::thread`(tokio 아님) | ADR-006: RT 전용 스레드. USB HID/serial = self-comm |
| **Q5 RobotProcess 통합** | `Option<JoystickThreadHandle>`, config 기반 optional spawn. shutdown 신호 공유 | 조이스틱은 선택적 설비 |
| **Q6 범위 경계 (제외)** | (a) auto/manual 모드 중재·command mux = **후속**(control 통합) (b) 실 USB HID 드라이버 = plugins/devices/ + TASK-086 (c) 본 TASK = trait + RT thread + shared state + StubJoystick + 테스트 | trait 먼저 → Stub 검증 → 실드라이버 (TASK-082 선례) |
| **Q7 테스트** | StubJoystick 주입형 + spawn/shutdown/heartbeat + staleness→중립 + deadman→중립 시나리오 | 기존 thread 테스트 패턴 |

---

## Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| **A** | `ports/probe-device/src/joystick/` — JoystickPort + types + StubJoystick (4-파일 slot) + lib.rs export | **Done** (#063) |
| **B** | `core/probe-runtime/src/joystick_thread.rs` — SharedJoystickState + JoystickThreadConfig + JoystickThreadHandle + spawn + joystick_loop | **Done** (#063) |
| **C** | RobotProcess 에 `Option<JoystickThreadHandle>` 통합 (attach_joystick post-spawn) | **Done** (#063) |
| **D** | Docs & Sync | **Done** (#063) |

---

## 산출물

| 파일 | 신규/수정 | 내용 |
|------|-----------|------|
| `ports/probe-device/src/joystick/types.rs` | **신규** | JoyAxes(sanitized clamp/NaN→0) + JoyButtons(u32 bitset) + JoystickCapability(4 flags) + JoystickState(NEUTRAL) |
| `ports/probe-device/src/joystick/port.rs` | **신규** | `JoystickPort: DeviceInfo` (capabilities / latest_state) |
| `ports/probe-device/src/joystick/stub.rs` | **신규** | StubJoystick(JoystickPort+DeviceDriver+Connectable 풀 스택) + StubJoystickNone |
| `ports/probe-device/src/joystick/mod.rs` | **신규** | re-export + 16 단위 테스트 |
| `ports/probe-device/src/lib.rs` | 수정 | joystick 모듈 + re-export (13번째 device 포트) |
| `core/probe-runtime/src/joystick_thread.rs` | **신규** | JoystickCommand + SharedJoystickState + JoystickThreadConfig + JoystickThreadHandle + spawn + joystick_loop (staleness/deadman fail-safe) + 6 테스트 |
| `core/probe-runtime/src/lib.rs` | 수정 | joystick_thread 모듈 + re-export |
| `core/probe-runtime/src/process.rs` | 수정 | RobotProcess `joystick_handle: Option<>` + attach_joystick + joystick_command + shutdown join 순서 + 1 통합 테스트 |

**테스트 델타**: +23 (probe-device +16, probe-runtime +7). workspace 1432 → **1455 tests**, clippy 0 (2 crates), fmt clean. 전체 워크스페이스 build 통과.

**fail-safe 핵심**: `joystick_loop` 매 tick — staleness(>stale_ticks) 또는 deadman 해제 시 `JoystickCommand::NEUTRAL`(active=false) 발행. panic 시 catch_unwind → NEUTRAL + DeviceState::Error + shutdown trigger.

---

## 알려진 제한/후속

| 항목 | 범위 | 비고 |
|------|------|------|
| **JoyAxes 차량 의미축 → 원시 패드 축 amendment** | **TASK-131 (ADR-018)** | 본 TASK 의 `JoyAxes{longitudinal,lateral,yaw,throttle}` 은 바인딩을 디바이스 포트에 미리 박은 것 — 매핑은 키네마틱스×어태치먼트마다 달라 config 계층이어야 함. 원시 축(left/right stick + triggers)으로 재정의 예정 |
| 게임패드(Xbox/PS) 실드라이버 | **TASK-132 (ADR-018 ②)** | `plugins/devices/probe-device-gamepad`, gilrs. deadman=enable 버튼 홀드 |
| 모델별 입력 바인딩 (drive + 어태치먼트 라우팅) | **TASK-133 (ADR-018 ③)** | TeleopBinding ModelConfig 섹션. auto/manual 중재 포함 |
| Supervisor heartbeat 등록 | 후속 | joystick 은 post-spawn attach 라 현재 supervisor 감시 목록 미등록 (heartbeat accessor 는 노출) |
| Force feedback (출력) | 후속 | 현재 입력 전용 (FORCE_FEEDBACK capability flag 만 예약) |
