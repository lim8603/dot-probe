# Architecture Decision Record (ADR)

---

## ADR ID
`ADR-018`

## 제목
Teleop Input Binding Architecture — 3계층 분리 (원시 입력 디바이스 / 보편 게임패드 드라이버 / 모델별 바인딩 프로파일)

## 상태
Accepted (2026-06-16) — 메서드/스키마 레벨 구현은 TASK-131~133 에 위임 · **Amendment 2026-10-05 (#249)** — 운영 모드는 운영 스위치가 정한다 · 조이스틱은 Manual 일 때만 · 조이스틱은 모드를 바꾸지 못한다

---

## ADR 필요성 판단

- [x] 확장성: 키네마틱스(differential/omni/ackermann/quadsteer …) × 탑재 어태치먼트(conveyor/lift/manipulator …) 조합마다 수동조작 매핑이 달라지는 변동성을 장기 구조로 규정.
- [x] 운영 영향: 새 로봇 모델 추가 시 매핑을 코드 재작성이 아닌 설정 교체로 처리 — 단일 바이너리 원칙(ADR-006 §4)과 정합.
- [x] 제약: 디바이스 포트(JoystickPort)가 원시 입력만 들고, 차량/어태치먼트 의미 해석을 포트 밖으로 밀어내는 경계.
- [x] 두 축 이상이 얽혀 ADR 로 남길 가치가 있다.

---

## Context (맥락)

TASK-083 에서 `JoystickPort` + `JoystickThread`(전용 RT 스레드, staleness/deadman fail-safe) 를 구현했다. 이때 `JoyAxes` 를 `{longitudinal, lateral, yaw, throttle}` 즉 **차량 의미로 해석된 축**으로 정의했다.

Human 의 현장 경험: **수동조작 매핑은 매번 달랐다 — (1) 키네마틱스 타입에 따라 (differential 은 lateral 없음, omni 는 lateral 있음, ackermann 은 steer 축), (2) 이동체 위에 무엇이 올라가 있는지에 따라 (conveyor / lift / fork / cobot 의 추가 제어).**

따라서 "Xbox/PS 패드를 고정 표준 레이아웃에 매칭" 이라는 단일 규약은 *디바이스 레벨(원시 패드 읽기)* 에는 맞지만 *바인딩(어느 축·버튼이 무엇을 움직이나)* 에는 틀리다. `JoyAxes` 를 차량 의미로 둔 것은 바인딩을 디바이스 포트에 미리 박은 것이라 이 변동성과 충돌한다.

## Decision Drivers (결정 요인)

- Xbox/PS/Switch 패드는 OS/HID 계층에서 **동일한 표준 게임패드 레이아웃**으로 정규화된다 (라벨만 A↔Cross 처럼 다름). → 원시 입력 표현·드라이버는 **보편(한 번만)**.
- 차량/어태치먼트 의미 해석은 **모델마다 다르다**. → 바인딩은 **데이터(config)**, 코드가 아니어야 한다.
- 게임패드엔 전용 deadman 스위치가 없다. → enable 버튼 홀드 방식(ROS `teleop_twist_joy` 정설)으로 모델별 지정.
- 기존 자산 재사용: `ControlRuntime<MobileProfile/AttachmentProfile>`(TASK-085), `ModelConfig.toml`(TASK-086), KinematicsModel, AttachmentPort 가 이미 그 변동성을 담는 자리.

## Options Considered (검토한 옵션)

### Option A: 디바이스 포트가 차량 의미축을 들고, 바인딩을 드라이버 config 로
- 장점: JoystickThread 가 바로 차량 명령에 가까운 값을 발행.
- 단점: 변동성이 드라이버에 분산. 어태치먼트 버튼은 별도 채널 필요. 포트가 키네마틱스 가정을 내포 → "원시 입력 디바이스" 추상화 깨짐.

### Option B: 3계층 분리 — 원시 입력 / 보편 드라이버 / 모델별 바인딩 (채택)
- 장점: 디바이스 포트는 원시·불변. 변동성 전부를 단일 바인딩 프로파일(데이터)로 집약 → 모델 추가 = toml 교체. 키네마틱스·어태치먼트 직교.
- 단점: `JoyAxes` 차량 의미 → 원시 축으로 amendment 필요(TASK-083 산출물 수정). 바인딩 해석 계층 신설.

## Decision (결정)

**Option B 채택 — 3계층 분리.**

```
① JoystickPort (ports/probe-device)  — 원시 게임패드 상태. 보편·불변.
     left_stick{x,y} · right_stick{x,y} · triggers{lt,rt}
     buttons(표준 레이아웃 인덱스) · deadman(bool)
                    │
② Gamepad 드라이버 (plugins/devices/probe-device-gamepad)  — Xbox/PS/Switch → ①. 보편.
     gilrs 로 물리 패드 정규화 + 핫플러그 + 데드존. deadman = 지정 enable 버튼 홀드.
                    │
③ TeleopBinding (ModelConfig.toml, 모델별)  — ★ 변동성 집약 계층
     · 키네마틱스별 축 바인딩:
         differential : left_y → v,  right_x → ω
         omni/mecanum : left_xy → vx,vy,  right_x → ω
         ackermann    : left_y → v,  left_x → steer
     · 어태치먼트별 버튼/축 바인딩: RB → lift up, LT hold → conveyor, D-pad → fork …
     · deadman/enable 버튼 인덱스 지정 (모델별 가변)
```

### 계층별 규정

1. **① JoystickPort = 원시 입력 디바이스.** 차량/어태치먼트 의미를 **모른다.** 표준 게임패드 버튼 인덱스 규약(SDL/W3C: 0=South(A/✕), 1=East(B/○), …, 4=L_Bumper, 5=R_Bumper, 6/7=Trigger, 8=Select, 9=Start, 10/11=Stick, 12~15=DPad, 16=Guide)을 명명 상수로 공유한다. `deadman` 은 안전 본질이라 버튼 비트셋과 분리된 전용 필드로 유지하고, ②/③ 이 채운다.
2. **② 드라이버 = 보편 정규화.** `gilrs` 가 벤더별 차이를 흡수하므로 모델당 재작성 불필요. enable 버튼 홀드 → `deadman` 채움.
3. **③ TeleopBinding = 모델별 데이터.** 키네마틱스 × 어태치먼트 변동성을 전부 흡수. 원시 ① 상태 → (a) 이동체 drive 명령(KinematicsModel 이 소비, differential 은 lateral 무시 등 기존 거동 유지) + (b) AttachmentPort 명령으로 라우팅. control 중재(auto/manual)와 함께 동작.

### JoystickThread fail-safe 불변

TASK-083 의 staleness/deadman → NEUTRAL fail-safe 는 ①/③ 무관하게 유지된다 — `deadman` 필드가 어떤 물리 버튼에서 오든, 떼는 순간(또는 read staleness) 중립이 발행된다.

## Consequences (영향)

- **TASK-083 산출물 amendment**: `JoyAxes{longitudinal,lateral,yaw,throttle}` → 원시 축(`left_stick`/`right_stick`/`triggers`) 으로 재정의. `JoystickState` 의 buttons/deadman/seq 골격은 유지. → **TASK-131**.
- **신규 드라이버**: `plugins/devices/probe-device-gamepad` (gilrs). → **TASK-132**.
- **신규 바인딩 계층**: `TeleopBinding` 스키마(toml) + 해석기, ControlRuntime/control 중재에 편입. → **TASK-133**.
- 표준 게임패드 버튼 인덱스 명명 상수는 ① 에 추가(보편).
- ADR-006 §4 단일 바이너리 + ModelConfig 조립, TASK-085 ControlRuntime\<T\>, TASK-086 Factory 와 정합 (바인딩은 ModelConfig 의 한 섹션).

## 관련

- TASK-083 (JoystickPort + JoystickThread, Done) — 본 ADR 의 출발점, `JoyAxes` amendment 대상.
- TASK-131/132/133 (amendment / gamepad 드라이버 / TeleopBinding) — 구현 위임.
- ADR-006 (Robot Port Architecture — §4 단일 바이너리/ModelConfig, JoystickPort = 전용 RT 스레드).
- ADR-016 (Probe Variant Hexagonal — R3 plugins/devices/, R4 단일 크레이트).
- TASK-085 (ControlRuntime\<T\>), TASK-086 (DeviceFactory/ModelConfig).
- 선례: ROS `teleop_twist_joy` (enable_button = deadman, enable_turbo), SDL GameController / W3C Standard Gamepad 매핑, `gilrs` 크레이트.

---

## Amendment 2026-06-16 (#063) — 2-모드 상호배타 안전 게이팅 + 인터록

### 배경

초안의 `deadman: bool` 단일 게이트는 현장 안전 모델을 표현하지 못한다(Human 현장 경험). 실제 수동조작은
**주행과 어태치먼트가 각자 다른 hold-to-run 버튼**을 쥐고 **동시에 눌리지 않는다**:

- **주행(Drive)** — `L1(PAD_LEFT_SHOULDER) 누름 AND NOT R1(PAD_RIGHT_SHOULDER)` → `ThumbLY→Speed`, `-ThumbRX→Omega`.
- **어태치먼트(Lift/Grip)** — `R1 누름` → `Y→LiftUp / A→LiftDown / X→Grip / B→Release`.
- **인터록**: 포트 노드에서 적재물이 실린 상태에서는 "Lift Up 완료 + Gripper grip 확인" 전 이동 금지(Speed/Omega=0 + 경고), grip 상태에서 Lift 제어 차단 등.

즉 **2-모드 상호배타(modal)**: 주행과 어태치먼트는 각자 hold-to-run enable 버튼(L1/R1)을 가지며 **동시 불가**.

### 안전 표준 근거

- **ISO 3691-4** (Driverless industrial trucks): 수동 조작 = **hold-to-run**(지속 작동 동안만 동작, 떼면 정지) + 감속.
- **IEC 60204-1 / ISO 12100**: hold-to-run 제어장치 / enabling device 일반 정의.
- ~~**ISO 10218-1**: 수동 모드 3-position enabling device.~~ **(#350 정정 — 근거에서 뺀다: ISO 10218-1 은 산업용 로봇(매니퓰레이터) 표준이고, 3단 허가 장치는 놓아도 · 꽉 쥐어도 정지해야 하는데 이 결정의 허가 입력 = 게임패드 범퍼 누름 유지는 2단이다 — 3단 허가 장치 요구를 채우지 않는다)**
- **2-모드 상호배타 + 인터록**: ISO 12100 본질안전설계·위험저감 + ISO 3691-4 수동모드 요구의 적용(한 번에 하나의 위험동작만, 적재물 안전 확인 전 이동 금지).

### 결정

`TeleopBinding` 을 단일 deadman → **모드 기반**으로 일반화한다:

- `drive_enable`(기본 L1=LEFT_BUMPER) + `attachment_enable`(기본 R1=RIGHT_BUMPER) 버튼 인덱스.
- **모드 해석**: R1 누름 → `Attachment` (우선), 아니고 L1 누름 → `Drive`, 아니면 `Idle`. (= 주행은 `L1 && !R1`.)
- `Drive` 모드: 스틱 → drive 명령, 어태치먼트 액션 없음. yaw 기본 `invert=true`(우향 스틱 = 우회전이 되도록 `-ThumbRX`).
- `Attachment` 모드: drive 강제 0, 버튼 → 어태치먼트 액션.
- `Idle`: `TeleopCommand::NEUTRAL`.
- **`JoystickState.deadman` 재정의** = "enable 버튼 **하나라도** 눌림"(`L1 || R1`). 게임패드 드라이버가 `enable_buttons` 집합으로 산출. → JoystickThread fail-safe 는 둘 다 떼야 NEUTRAL (R1만 눌러 어태치먼트 조작 중 state 가 wipe 되지 않음).
- **인터록 seam**: `apply` 가 `TeleopInterlock` 을 받아 (a) 주행 허용 여부 (b) 개별 어태치먼트 액션 허용 여부를 veto(사유 포함). 현재(pre-Phase 2)는 `PermissiveInterlock` 기본; **구체 조건(Lift Up 완료/Gripper grip 등)은 AttachmentPort(TASK-084) 의 상태에 바인딩 — Phase 2 에서 모델별 `TeleopInterlock` 구현으로 연결**. `TeleopCommand` 은 활성 `mode` 와 veto 사유(`blocked`)를 운영자 피드백용으로 carry.

### 영향

- `teleop.rs` 갱신 (TASK-133 산출물 amend): `TeleopMode`, `drive_enable`/`attachment_enable`, `TeleopInterlock`/`PermissiveInterlock`, `apply`/`apply_with_interlock`.
- gamepad 드라이버 `GamepadConfig.enable_buttons` 다중화(기본 [L1, R1]), deadman = any held.
- 구체 어태치먼트 인터록 조건은 **Phase 2 (TASK-084 AttachmentPort)** 진입 시 모델별 구현으로 완성 — 본 amendment 는 mechanism/seam 까지.

## Amendment 2026-10-05 (#249 · Pulse) — 운영 모드는 운영 스위치가 정하고, 조이스틱은 Manual 일 때만

**Master (#249).** *"운영 스위치 (Manual - Auto - Maint)가 Manual 일때만 조이스틱 입력을 받아들이므로, 운영중 로봇을 잠시 멈추기 위해 동작중인 로봇을 메뉴얼로 돌려놓기도 해, 이때 작업은 취소되는게 아니고, 다시 Auto가 되면 이어서 작업하면 되."* · *"움직이던 로봇을 Manual을 돌리면 위험하겠지만, 실제로 돌아가고, 최대한 안전하게 정지하면 되."* · *"운영 모드는 아마도 ISO 기준일 것이고, 조이스틱 입력은 모드가 Manual 일때만, 맞아 조이스틱이 모드를 바꾸지 못해."* · 스위치 없는 로봇 = 소프트웨어 운영 스위치(권고대로).

**바뀐 점.** 이전 구현은 조이스틱의 「누르고 있는 동안만 움직이는 버튼」(L1 · R1)을 잡으면 런타임이 모드를 Manual 로 바꾸고, 놓으면 되돌렸다 — 소프트웨어가 모드를 고른 셈이었다. 또 자동 주행 중 Manual 이 되어도 경로를 계속 달렸다.

- **모드 = 운영 스위치의 위치**(ISO 3691-4 의 자동 · 수동 · 정비). 사람이 돌리고 소프트웨어는 읽기만 한다. 로봇의 운영 스위치 장치(`OperatingSwitchPort`)를 매 주기 읽어 제어 루프가 매 틱 모드로 반영한다. 첫 읽기 전 · 위치가 없거나 둘이면 「모름」.
- **조이스틱 입력은 Manual 일 때만 받는다.** 조이스틱은 모드를 바꾸지 못한다.
- **자동이 아닌 모드(수동 · 정비 · 모름)가 되면 달리던 로봇은 평소 감속으로 그 자리에 선다** — 태스크 · 경로는 유지하고, 자동으로 돌아오면 이어서 간다(잠시 세우기 용도). 안전 일시정지가 즉시 정지를 요구하면 그쪽이 이긴다.
- **스위치 장치가 없는 로봇 = 소프트웨어 운영 스위치**(기본 자동). 스위치 장치가 붙어 있으면 소프트웨어 스위치는 거부한다 — 로봇의 스위치를 사람이 돌린 것이 이긴다.
- 스위치 장치가 말이 없으면 `OPERATING_SWITCH_COMM_LOSS`(Danger · 일시정지).
- 조이스틱으로 실제 주행하는 기능은 아직 연결되지 않았다 — 연결할 때 이 규칙(수동일 때만)으로 거른다. 소프트웨어 스위치를 콘솔에서 돌리는 길은 관제 ↔ 로봇 계약(메인 세션 몫)이 생길 때.

