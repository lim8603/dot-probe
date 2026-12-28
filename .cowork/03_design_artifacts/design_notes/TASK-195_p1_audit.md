# TASK-195 P1 — 실시간 경로 실사 (할당 · 잠금 · 막히는 호출)

- 일자: 2026-09-26 (#220) · 조사: analyst(Opus 5.5, 읽기 전용) · 기준: ADR-078 ② · ③
- 외부 크레이트(crossbeam-channel 0.5.15 · arc-swap 1.9.2 · gilrs-core 0.6.8)는 레지스트리 소스를 직접 읽어 확인했다.
- 셈은 **tick 경로만**이다. 기동 · 종료 · panic 경로는 §6 에 따로 적었다.

## 1. 요약

- **제어 스레드가 가장 크다.** 매 tick `std::sync::Mutex` 를 6번 잡는다. 그중 하나는 비실시간 tokio 브리지와, 셋은 준실시간 알고리즘 스레드와 공유한다. 매 tick `Vec` 할당도 1번 있다(`probe-robot/runtime.rs:583`).
- **안전 스레드**는 매 tick Mutex 2번과 `Arc::new` 1번(`SharedHealth::publish`)이다.
- **모든 실시간 스레드가 상대 시간 `std::thread::sleep` 으로 주기를 기다린다**(`thread.rs:284` · ADR ③-4 위반 → P3).
- **안전 판정 도메인 로직(`probe-robot`)은 할당 · 잠금 · I/O 가 0이다.**
- 스레드 사이 채널은 모두 bounded crossbeam 이고 실시간 쪽은 `try_*` 만 쓴다(노드 할당 없음 · 막히지 않음).

## 2. 실시간 경로 스레드

| 스레드 | 주기 | 대기 | 실시간 경로 |
|---|---|---|---|
| `probe-safety` (`safety_thread.rs` `safety_loop`) | 10 ms | `TickTimer::wait` → 상대 `sleep` | 예 |
| `probe-control` (`control_thread.rs` `control_loop`) | 20 ms(설정) | 같음 | 예 |
| `device-{id}` (`device_task.rs` `device_task_loop`) | 설정(서버 50 ms) | 성공 때만 `timer.wait` · 실패 경로는 즉시 재연결 또는 `sleep` | 예 — 지금은 산출물을 읽는 곳이 없다 |
| `relay-{id}` (`sensor_update_task_loop`) | 설정 | `timer.wait` | 예 — 운영 호출처 없음(테스트만) |
| `probe-joystick` | 10 ms | `timer.wait` | **판정 보류(§7-1)** — 장치를 읽고 제어 루프가 매 tick 먼저 읽는다 |
| attachment (`attachment_runtime.rs`) | 20 ms | `tokio::time::sleep` | 아니오(현재 tokio) — §7-2 |
| localization · navigation · perception | 플러그인 | `TickTimer` | 준실시간 |
| AsyncBridge · Supervisor · recording · maintenance | — | tokio | 비실시간 |

`probe-clock` 은 의존성으로만 있고 `src` 에서 쓰지 않는다.

## 3. 실사 표 (칸 = 매 tick / 조건부)

| 파일 | 할당 | 잠금 | 막히는 호출 | tracing |
|---|---|---|---|---|
| `core/probe-runtime/src/thread.rs` | 1 / 0 | 0 | 1 / 1 | 0 / 1 |
| `core/probe-runtime/src/safety_thread.rs` | 0 | 2 / 0 | 0 | 0 / 1 |
| `core/probe-runtime/src/brake_binding.rs` (브레이크 설정 때만) | 0 | 0 | 0 | 0 / 1 |
| `ports/probe-device/src/brake/stub.rs` (유일한 `BrakePort` 구현) | 0 / 2 | 0 / 1 | 0 | 0 |
| `core/probe-runtime/src/control_thread.rs` | 0 / 2 | **6 / 0** | 0 | 0 / 5 |
| `core/probe-robot/src/runtime.rs` | **1** / 2 | 0 | 0 | 0 |
| `core/probe-robot/src/{safety,mapping,power_envelope,charge_progress,health,motion,path_follower,odometry,kinematics,motor}.rs` | 0 | 0 | 0 | 0 |
| `core/probe-runtime/src/joystick_thread.rs` | 0 | 1 / 0 | 0 / 2 | 0 / 2 |
| `plugins/devices/joysticks/probe-device-gamepad/src/driver.rs` | 0 / 3 | 0 | 1(비차단 syscall) / 1 | 0 |
| `core/probe-runtime/src/device_task.rs` | 0 | 0 | 0 / 5 | 0 / 13 |
| `plugins/devices/bms/probe-device-bms-virtual/src/lib.rs` | 0 | 0 | 0 | 0 |

**스레드별 매 tick:** 안전 = 할당 1 · 잠금 2 · 수면 1 / 제어 = 할당 1 · 잠금 6 · 수면 1 / 조이스틱 = 잠금 1 · 수면 1 · syscall 1+ / 장치(성공 경로) = 수면 1.

tracing 은 지금 robot 서버에 구독자가 없어 비용이 거의 없다. 구독자를 넣는 순간 모든 조건부 로그가 할당 · 출력 잠금 · I/O 가 된다.

## 4. 항목 (난이도 · 대체)

| 위치 | 무엇 | 난이도 | 대체 |
|---|---|---|---|
| `thread.rs:168` | `Arc::new(RuntimeHealthSnapshot)` 매 안전 tick | 하 | `Copy` 값 → seqlock · 삼중 버퍼(또는 미리 잡은 `Arc` 풀) |
| `thread.rs:284` | 상대 `sleep` 주기 대기 | 중 | 단조 절대 기한(`clock_nanosleep` `TIMER_ABSTIME` · 다음 기한 = 이전 + 주기), 다른 OS 폴백 |
| `thread.rs:286 · :291` | 초과 경고 포맷 · `yield_now` | 하 | 초과 횟수 · 최대치를 원자 카운터로, 비실시간이 기록 |
| `safety_thread.rs:441` | `Mutex<BatteryStatus>` 읽기(쓰기 = 제어 `:376`) | 하 | 삼중 버퍼 · seqlock (실시간끼리 우선순위 역전 후보) |
| `safety_thread.rs:442` | `Mutex<ContactorBankStatus>` (운영 쓰기 없음) | 하 | 같음 |
| `brake/stub.rs:303-307` | 명령 `Mutex` · `HashMap` 첫 삽입 | 중 | `BrakePort` 가 `&self` 명령 API 라 내부 가변성이 강제된다 → `BrakeId` 별 원자 배열 또는 SPSC 명령 링(P7 과 함께) |
| `control_thread.rs:337` | `Mutex<JoystickCommand>` | 하 | seqlock · 원자 패킹 |
| `control_thread.rs:380` | `Mutex<Option<Pose>>` 워치 — **상대가 tokio AsyncBridge** | 하 | 삼중 버퍼 · seqlock |
| `control_thread.rs:383-385` | 알고리즘 출력 워치 `Mutex` ×3 (읽은 값을 쓰지 않는다) | 하 | 삼중 버퍼 |
| `control_thread.rs:406` | `TaskSpec::new(.., "navigate")` `String` (명령 때) | 하 | `&'static str` · enum, 또는 비실시간에서 만들어 넘김 |
| `control_thread.rs:407` → `path_follower.rs:60` | `Vec<Waypoint>` 를 비실시간이 할당 · 실시간이 해제 | 중 | 기동 때 고정 용량 경로 버퍼(이중 버퍼) |
| `probe-robot/runtime.rs:583 · :588 · :499` | `drain(..).collect()` → 매 tick `Vec<RuntimeEvent>` | 중 | `tick_into(&mut impl Extend)` · 고정 용량 `pending_events` |
| `joystick_thread.rs:372` | `Mutex<JoystickCommand>` 쓰기 | 하 | 위와 짝 |
| `gamepad/driver.rs:122` | `gilrs.next_event()` = epoll + evdev `read` 매 tick | 중 | evdev 읽기를 비실시간 스레드로, 실시간은 복사만 |
| `gamepad/driver.rs:146` | `Gilrs::new()` — udev 열거 · 장치 open · hotplug 스레드 생성 | 중 | 연결 · 재연결을 비실시간으로 · 없음은 연결 실패 + 백오프 (§7-5) |
| `device_task.rs` 복구 경로 | `connect(5 s)` · `disconnect(3 s)` · `reset` · `sleep` ×2 | 중~상 | 연결 관리(비실시간)와 주기 I/O(실시간) 분리 · 실시간은 「연결됨」 원자 플래그만(P7 과 함께) |

## 5. 스레드 사이 교환 (P3 입력)

| # | 방향 | 타입 | 현재 | 비고 |
|---|---|---|---|---|
| 1 | 안전 → 제어 | `RuntimeHealthSnapshot` (Copy) | `ArcSwap` | 잠금 없음 · 발행마다 할당 |
| 2 | 제어 → 안전 | `BatteryStatus` (Copy) | `Mutex` | 실시간끼리 잠금 · 값은 시뮬 스칼라(BMS 장치 아님) |
| 3 | (운영 쓰기 없음) → 안전 | `ContactorBankStatus` (Copy) | `Mutex` | 테스트만 |
| 4 | 임의 → 안전 | E-Stop `bool` | `AtomicBool` | 운영 호출처 없음(§7-8) |
| 5 | AsyncBridge → 제어 | `ControlCommand` (`Vec<Waypoint>` 포함) | crossbeam `bounded(64)` | 해제가 실시간에서 |
| 6 | 제어 → 비실시간 | `RuntimeEvent` | crossbeam `bounded(256)` | 가득 차면 버림 · 수신자 복제로 사실상 MPMC |
| 7 | 제어 → 비실시간 | `Pose` (Copy) | `Mutex<Option<T>>` 워치 | **실시간과 tokio 가 잠금 공유** |
| 8 | 준실시간 → 제어 | 알고리즘 출력 ×3 (힙 없음) | `Mutex<Option<T>>` 워치 ×3 | 읽은 값 미사용 |
| 9 | 제어 → nav | `NavGoalCommand` | crossbeam `bounded(8)` | — |
| 10 | 조이스틱 → 제어 | `JoystickCommand` (Copy) | `Mutex` | 실시간끼리 잠금 |
| 11 · 12 | 장치 ↔ 관리자 | `DeviceState` · auto_connect | 원자 변수 | 이미 잠금 없음 |
| 13 | 실시간 → Supervisor | heartbeat · shutdown | 원자 변수 | 감시는 안전 · 제어만(B77) |
| 14 | 안전 ↔ 브레이크 | 명령 · 텔레메트리 | `Arc<dyn BrakePort>` + 구현 내부 `Mutex` | panic 경로도 같은 `Arc` |
| 15 | 장치 → (없음) | — | 드라이버를 스레드가 독점 | **장치 → 안전 · 제어 교환이 아직 없다** |

## 6. 이미 규칙을 지키는 것 · 셈에서 뺀 것

- 안전 판정(`SafetyMonitor::check` · 등급 변환 · `PowerEnvelope::compute` · `ChargeProgressMonitor::update` · `HealthDemand::from_signals`)과 제어 산술(`motion` · `path_follower` · `odometry` · `kinematics` · `motor`)은 `Copy` 값과 산술뿐이다. 시계 대신 `battery.timestamp_ms` 를 쓴다.
- `SharedHealth` 는 섞인 사이클을 구조로 막는다(`thread.rs:450` 테스트). 단일 신호는 이미 원자 변수다.
- 교환 타입(알고리즘 출력 · `Pose` · `JoystickCommand` · `BatteryStatus`)이 모두 힙 없는 `Copy` 라 잠금 → 삼중 버퍼 · seqlock 전환이 쉽다.
- 셈에서 뺀 것: 스레드 생성(`Vec::new` · 채널 · `format!` 이름), 루프 앞 초기화(`RobotRuntime::new` 의 `Box<dyn ForwardKinematics>`), 루프 뒤 정리, panic 경로, `device_manager.rs` 전체(호출자 스레드의 제어면).

## 7. 판정하지 못한 것 · 곁가지

1. **조이스틱의 등급** — 지금은 제어가 `active` 로 모드만 바꾸고 `TeleopBinding` 주행 명령은 제어 루프에 연결돼 있지 않다. 수동 주행이 연결되면 hard 가 분명하다. **P2 는 조이스틱에 실시간 설정을 걸지 않았다**(매 tick syscall 과 재연결 반복을 SCHED_FIFO 로 돌리면 해가 된다 — 읽기 분리가 먼저).
2. **attachment(리프트 밸브 등)를 tokio 에 두는 것** — ADR-078 ② 「장치 I/O = 실시간」과 ADR-006 §2 가 어긋나 보인다.
3. **장치 스레드 산출물이 아무 데도 가지 않는다** — 안전의 배터리 입력은 제어의 시뮬 스칼라다. 실물 BMS · 접촉기 → 안전 경로를 장치 스레드로 할지 버스 마스터(P7)로 할지는 P3 전에 정한다.
4. tracing 비용은 구독자 설정에 달렸다(현재 구독자 없음).
5. **gamepad 재연결 반복(추측 포함)** — 패드가 없으면 `connect` 성공 → `read` `NotConnected` → `disconnect` → 다음 tick `connect` 로 약 20 ms 마다 `Gilrs::new()`(hotplug 스레드 생성)가 반복된다고 본다. `Gilrs::new()` 가 패드 없이 `Ok` 인지 · drop 때 스레드가 정리되는지는 미확인. 운영 코드에서 `GamepadDriver` 를 붙이는 곳은 아직 없다.
6. debug 빌드 전용 `std::thread::current()`(`safety.rs:573`)의 첫 호출 할당 여부 미확인.
7. 실물 브레이크 드라이버의 잠금 여부는 판정 불가(스텁뿐) — `&self` 명령 API 는 설계 안건.
8. **소프트웨어 E-Stop 이 안전 스레드에 닿지 않는다(주 세션 확인)** — `ControlCommand::EmergencyStop` 은 `RobotRuntime::emergency_stop`(속도 0 · 경로 비움 · 고장 축)만 하고, `SafetyInputs::request_estop`(전 정지 봉투 · 브레이크 강제 체결 경로)은 운영 호출처가 0이다. 의도인지는 Master 판단.

## 8. Master 결정 (#220 「권고대로」)

- **§7-8 소프트웨어 E-Stop** = 안전 스레드로도 보내 브레이크까지 체결 · 해제는 명시적 해제 명령으로만 → **Done `7b8337ba`**. 해제 직후 해제 전 안전 주기의 스냅샷이 E-Stop 을 다시 거는 경합을 해제 세대 카운터(`estop_clears`)로 막았다(변이 확인). 곁가지: `tick_with_envelope` 가 쌓인 이벤트를 비워 **안전 등급으로 걸린 E-Stop 의 `FaultChanged` 가 보고되지 않던 결함**도 고쳤다.
- **§7-1 조이스틱** = 수동 주행을 연결할 때 장치 읽기를 비실시간 스레드로 분리한 뒤 실시간 등급으로 올린다.
- **§7-2 attachment** = 이 항목은 앞 보고에 권고가 없었다. AI 권고(Master 확인 대기): 시퀀스 · 상태 기계(올림 · 내림 · 유지)는 지금처럼 tokio(ADR-006 §2)에 두고, **실 액추에이터의 주기 I/O 만** 장치 I/O 실시간 경로(버스 마스터 · P7)로 보낸다 — ADR-078 「장치 I/O = 실시간」은 버스 I/O 에 걸리고, 순서 판단에는 걸리지 않는다.
