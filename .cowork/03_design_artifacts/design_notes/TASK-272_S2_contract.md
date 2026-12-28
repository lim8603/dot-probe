# TASK-272 S2 — 로봇 모델의 값을 콘솔에서 고르고 관제가 로봇에 넘기는 계약

> #649 에 정함(서브에이전트의 초안을 검수해 받아들임). 규칙 = [TASK-272](../../04_implementation/tasks/TASK-272.md) §1 · [ADR-088](../adrs/ADR-088.md). 「제안」이라고 쓴 범위는 실측의 근거가 없는 넉넉한 값이고, 만들 때 다시 본다.

기준 = develop `04cc5c644` · 소스를 읽기만 함(빌드 · 시험 · 실행 없음) · 「제안」이라고 쓴 숫자와 이름은 아직 정해진 것이 아니다.

경로 줄임: `config.rs` = `core/probe-runtime/src/config.rs` · `conduit.proto` = `plugins/adapters/interfaces/probe-fleet-interface-conduit/proto/conduit.proto` · `port/handover.rs` = `ports/probe-fleet-interface/src/handover.rs` · `conduit/handover.rs` = 같은 conduit 어댑터의 `src/handover.rs` · `fleet/` = `servers/fleet/src/` · `robot/` = `servers/robot/src/` · `solution/` = `servers/solution/src/` · 앞이 없는 `runtime.rs` = `core/probe-robot/src/runtime.rs` · `mqtt.rs` · `port_work.rs` = `robot/` 의 것 · `safety_thread.rs` · `control_thread.rs` = `core/probe-runtime/src/` 의 것.

## 0. 결론

**대상 = 값 30 개(사람 17 · 모델을 만드는 사람 13) + 알람마다의 속성 6 가지**(고칠 수 있는 알람 111 개). 길은 지금의 「로봇 설정」 범위(`RobotSettings`)를 넓혀 그대로 쓴다. 새 명령이나 새 인계는 만들지 않는다.

계약을 넓히기 전에 알아야 할 것 다섯:

1. **지금은 설정 하나가 틀리면 인계 전체가 버려진다.** `conduit/handover.rs:465-469` 가 설정의 오류를 `InitRobot` 전체의 오류로 올리고, 로봇은 경고 로그만 남긴다(`robot/fleet_link/mqtt.rs:1019`). 관제는 5 초마다 다시 보내고(`fleet/robot_handover.rs:22`), 그 로봇은 인계를 마치지 못해 일을 받지 못한다. 칸이 2 개에서 30 여 개로 늘면 그대로 둘 수 없다 → **묶음마다 거절**하고 나머지는 받는다(§2.4).
2. **옛 로봇에 새 칸을 보내면 알람이 영원히 선다.** 옛 로봇은 모르는 칸을 버리고 해시를 셈하므로 관제의 해시와 맞지 않는다. 5 초마다 다시 보내고 15 초 뒤 `robot_settings_undelivered` 가 내려가지 않는다(`fleet/robot_handover.rs:252-281` · `fleet/runtime.rs:2584-2660`). → 로봇이 「받을 줄 안다」고 말한 때만 보낸다(§2.5).
3. **「넘기지 않으면 파일의 값」은 지금의 로봇이 지키지 않는 규칙이다.** 지금은 칸이 비면 아무 명령도 내지 않아 **직전에 받은 값이 남는다**(`robot/fleet_link.rs:2203-2212`). 게다가 받은 설정은 메모리에만 있어 다시 켜면 관제를 만날 때까지 파일의 값으로 돈다. → 로봇은 「파일의 값 위에 받은 값을 덮은 것」을 매번 새로 셈하고, 받은 값을 디스크에 둔다(§2.3).
4. **배터리 온도 기준은 경보만 바꾸면 안 된다.** 같은 온도가 감속표에 상수로 한 번 더 있다(§4). 저온 기준만 −20 ℃ 로 바꾸면 −10 – −20 ℃ 에서 **알람 없이 선다**(무언정지 · P16).
5. **알람의 등급 규칙은 지금의 문장보다 좁아야 한다.** 막혀 있는 것은 정지 등급(Emergency · Critical)뿐이다. 스캐너의 SW 보호 필드 · 위치 상실은 Danger(일시정지)라, 지금 규칙대로 화면에 열면 콘솔에서 「감속만」으로 낮출 수 있다(§3).

## 1. 대상 값

### 1.0 읽는 법

- **언제 바뀌나**: **바로** = 다음에 그 값을 쓸 때부터. **섰을 때** = 일이 없고 짐도 없이 서 있을 때 로봇이 스스로 바꿈(짐이 실려 있거나 실렸을 수 있으면 미룸: 바뀐 이재 쪽으로 그 짐을 내려놓지 못할 수 있음 · #654)(배치를 켜는 때와 같은 자리 · `robot/fleet_link.rs` `settle()`). **다시 켤 때** = 다음 기동부터. 언제 바꿀지는 로봇이 정하고, 기다리는 동안은 「기다리는 중」이라고 말한다.
- **느슨한 쪽** = 잘못 넣으면 안전이나 감시가 줄어드는 방향.
- 범위: 로봇이 지금 거절하는 한계는 근거 줄이 있고, 「제안」은 화면과 계약에 새로 두자는 한계다. **파일에는 지금의 넓은 한계를 그대로 둔다.**
- 전선(계약)의 단위는 정수: ms · mm · µm · mrad · µrad · ℃.

### 1.1 사람이 고르는 것 (17)

| # | 이름(제안) | 뜻 | 단위 · 범위 · 기본 | 지금 읽는 곳 | 언제 바뀌나 | 느슨한 쪽 |
|---|---|---|---|---|---|---|
| 1 | `start_warning.standstill_ms` | 얼마나 서 있었으면 출발 전에 경고하나 | ms · 로봇 0 – 3,600,000(`config.rs:1014`) · 화면 제안 0 – 60,000 · 기본 10,000 | `config.rs:680` → `robot/assembly.rs:353` → `core/probe-robot/src/runtime.rs:598` | 바로(하던 경고는 그대로 마침) | 길게 |
| 2 | `start_warning.warning_ms` | 경고하는 시간 | ms · 로봇 0 – 3,600,000 · 화면 1,000 – 30,000 · 기본 2,000 · 0 = 경고 없음은 파일에서만(§7) | `config.rs:682` → 같은 길 | 바로 | 짧게 · 0 |
| 3 | `start_up.block_work_until_tested` | 브레이크 풀기 시험이 확인될 때까지 새 일을 거절 | 예 · 아니오 · 기본 아니오 | `config.rs:376` → 쓰임은 알람 표 한 곳(`config.rs:1276-1280` · `BRAKE_REENGAGE_UNCONFIRMED`) | 섰을 때(알람 표와 함께) | 아니오 |
| 4 | `alarms.resume_hold_ms` | 일시정지의 원인이 풀린 뒤 다시 출발하기까지. 모든 일시정지 알람의 공통값 | ms · 제안 1,000 – 60,000 · 기본 3,000 | **파일에 공통 칸이 없음.** 상수 `core/probe-robot/src/alarm.rs:124` · 알람마다의 칸만 있음(`config.rs:900`) | 섰을 때 | 짧게 |
| 5 | `after_charge.contactor` | 충전 뒤 컨택터가 열렸는지 점검 | 예 · 아니오 · 기본 아니오 | `config.rs:135` → `robot/assembly.rs:247-253` · `robot/fleet_link/mqtt.rs:1671-1691` | 바로(다음 충전) | 아니오 |
| 6 | `after_charge.steer` | 충전 뒤 조향 점검 | 예 · 아니오 · 기본 아니오 | `config.rs:135` · `:142` → `robot/assembly.rs:336-341` · `runtime.rs:601` | 다음 충전부터(#654) | 아니오 |
| 7 | `after_charge.every_charges` | 몇 번째 충전마다 점검하나 | 번 · 로봇 1 이상(`config.rs:205`) · 제안 1 – 1,000 · 기본 1 | `config.rs:139` → `mqtt.rs:1690` | 바로 | 크게 |
| 8 | `start_up.first_pose_timeout_ms` | 켠 뒤 첫 위치를 찾을 때까지. 넘으면 알람(`LOCALIZATION_INIT_TIMEOUT`) | ms · 로봇 한계 없음 · 제안 10,000 – 3,600,000 · 기본 = 알고리즘의 값(말하지 않으면 180,000 · `ports/probe-localization/src/lib.rs:133`) | `config.rs:1370` → `robot/assembly.rs:360-367` → `core/probe-runtime/src/control_thread.rs:505-514` | 다시 켤 때 | 길게(알람이 늦음) |
| 9 | `docking.position_um` | 도킹 자리에서 벗어나도 되는 거리 | µm · 로봇 0 초과 · 제안 1,000 – 100,000 · 기본 = 없음(판정 안 함) | `config.rs:663` → `robot/assembly.rs:300` → `robot/port_work.rs:1854` | 바로(다음 설비 작업) | 크게 |
| 10 | `docking.heading_urad` | 같은 각도. 9 와 한 쌍으로만 보냄 | µrad · 로봇 0 초과 · 제안 1,000 – 175,000 | `config.rs:665` → 같은 길 | 바로 | 크게 |
| 11 | `fork.leave` | 진입 노드에서 리프트가 목표 높이에 얼마나 가까워지면 출발하나 | mm · 0 이상 또는 「기다리지 않고 바로」 · 기본 = 바로 | `config.rs:598` → `robot/port_work.rs:1727-1731` | 바로(다음 설비 작업) | 바로 · 크게 |
| 12 | `fork.wait_ms` | 그 높이를 기다리는 한계. 넘으면 `LIFT_HEIGHT_NOT_REACHED` | ms · 로봇 0 초과 – 3,600,000(`config.rs:1256`) · 제안 1,000 – 600,000 · 파일에 반드시 있음 | `config.rs:599` → `port_work.rs:1744-1757` | 바로 | 길게(알람이 늦음) |
| 13 | `panel.long_press_ms` | 리셋 단추를 얼마나 누르면 시스템 리셋인가 | ms · 로봇 1,000 – 60,000(`config.rs:998`) · 화면 제안 5,000 – 60,000(Master 「3 초는 너무 짧다」) · 기본 10,000 | `config.rs:503` → `robot/assembly.rs:377-380` → `control_thread.rs:750` | 바로(누르고 있는 단추는 그대로) | 짧게 |
| 14 | `battery_temperature.warning_c` | 경고(감속) | ℃ · 기본 50 | **파일에 없음.** 상수 `core/probe-robot/src/safety.rs:297` | 섰을 때 | 높게 |
| 15 | `battery_temperature.danger_c` | 위험(일시정지) | ℃ · 기본 55 · 경고보다 2 이상 높아야 함(`safety.rs:215` · `:446`) | 같음 `:298` | 섰을 때 | 높게 |
| 16 | `battery_temperature.emergency_c` | 비상(정지) | ℃ · 기본 60 · 제안 상한 65(§7) | 같음 `:299` | 섰을 때 | 높게 |
| 17 | `battery_temperature.low_c` | 저온 비상 | ℃ · 기본 −10 · 제안 −20 – 0 | 같음 `:300` | 섰을 때 | 낮게 |

- 14 – 17 은 **넷을 한 번에만** 보낸다. 서로의 차례(저온 < 경고 < 위험 < 비상)가 규칙이라 하나만 바꾸면 파일의 값과 섞여 거절될 수 있다.
- 11 은 파일의 뜻이 「없음 = 바로 출발」이다. 비움은 「파일의 값」이므로 「바로 출발」을 따로 말할 수 있어야 한다(§2.1 의 `oneof`).
- 6 의 걸림돌: 파일은 점검을 끈 채로 조향 스위치의 자리(`[behavior_check.steer]`)를 적지 못한다(`config.rs:919-923` 이 거절). 그래서 화면에서 점검을 켜면 스위치를 모르는 채 점검한다 → 로봇이 이 거절을 걷고, 스위치의 자리는 점검과 무관하게 파일에 적게 한다.
- 5 · 6 은 달린 장치가 있어야 한다: 컨택터의 보조 접점(`core/probe-runtime/src/process.rs:779-786`) · 조향 바퀴(`core/probe-robot/src/steer_check.rs:64-67`). 지금은 없으면 **기동이 멈춘다**. 넘겨받은 값이면 그 묶음만 거절해야 한다.
- 3 은 `brake_release_test = false` 인 모델에서는 뜻이 없다. 화면은 그렇게 말한다(로봇이 쥔 값의 보고에 실린 `not_fitted`).

### 1.2 모델을 만드는 사람이 적는 것 (13)

| # | 이름(제안) | 뜻 | 단위 · 범위 · 기본 | 지금 읽는 곳 | 언제 바뀌나 | 느슨한 쪽 |
|---|---|---|---|---|---|---|
| 18 | `faces.transfer_mrad` | 이재 장치가 달린 쪽(머리에서 왼쪽으로 잰 각도 · 여럿) | mrad · −3,142 – 3,142 · 제안 1 – 8 개 · 기본 = 앞 하나 | `config.rs:329` → `robot/assembly.rs:298` · 관제에 알림 `port_work.rs:2020-2031` | 섰을 때 + 다시 알림 | 틀린 쪽 = 도크를 거절하거나 반대로 들어감 |
| 19 | `faces.charge_mrad` | 충전 접점이 달린 쪽 | 같음 | `config.rs:335` → `robot/assembly.rs:299` | 섰을 때 | 같음 |
| 20 | `braking.without_regen` | 배터리로 되돌리지 않고도 감속하는 모델인지 | 예 · 아니오 · 기본 아니오 | `config.rs:529` → `robot/assembly.rs:359` → `core/probe-robot/src/power_envelope.rs:208` | 섰을 때 | **예**(배터리의 충전 전류 한계를 감속에서 뺌) |
| 21 | `fork.under_mm` | 집을 때 적재면 아래로 들어가는 여유 | mm · 0 이상(`config.rs:1246`) · 제안 상한 500 | `config.rs:594` → `port_work.rs:1926` | 섰을 때 | 작게(짐에 닿음) |
| 22 | `fork.over_mm` | 적재면 위로 드는 여유 | 같음 | `config.rs:595` → `port_work.rs:1927` | 섰을 때 | 작게(짐이 끌림) |
| 23 | `precise_drive.align_urad` | 정밀 구간에 들기 전 이만큼까지 방향을 맞춤 | µrad · 제안 1,700 – 87,000 · 기본 8,727(0.5°) · 24 이하 | `config.rs:620` | 섰을 때 | 크게 |
| 24 | `precise_drive.depart_urad` | 돌지 않고 출발해도 되는 방향 오차 | µrad · 제안 17,000 – 524,000 · 기본 87,266(5°) | `config.rs:621` · 관제가 도크 배정에 씀 `fleet/dock_fit.rs:75 · 103` · `fleet/fleet_core/rejoin.rs:423` | 섰을 때 + 다시 알림 | 크게 |
| 25 | `precise_drive.approach_zone_mm` | 끝에서 이만큼 앞부터 천천히 | mm · 제안 50 – 2,000 · 기본 250 | `config.rs:622` | 섰을 때 | 짧게 |
| 26 | `precise_drive.creep_mmps` | 그때의 속도 | mm/s · 제안 10 – 300 · 기본 50 | `config.rs:623` | 섰을 때 | 빠르게 |
| 27 | `precise_drive.settle_mmps` | 마지막에 이보다 느리게 가지 않음 | mm/s · 제안 5 – 100 · 기본 10 · 26 이하 | `config.rs:624` | 섰을 때 | 빠르게 |
| 28 | `precise_drive.stop_um` | 끝에 이만큼 가까우면 멈춤 | µm · 제안 500 – 20,000 · 기본 2,000 | `config.rs:625` | 섰을 때 | 크게 |
| 29 | `precise_drive.node_stop_um` | 노드 가운데에 이만큼 가까우면 선 것으로 봄 | µm · 로봇 50,000 이하(`config.rs:1197-1200`) · 기본 10,000 | `config.rs:626` | 섰을 때 | 크게 |
| 30 | `precise_drive.arrive_offset_um` | 이보다 벗어나 닿으면 실패 | µm · 제안 1,000 – 50,000 · 기본 5,000 | `config.rs:627` | 섰을 때 | 크게 |

- 23 – 30 은 모두 `ModelConfig::leg_tuning()`(`config.rs:1105`)이 읽어 `robot/assembly.rs:302 · 354` 두 곳에 넘긴다. **주행(runtime)과 도킹 판정(`DockingModel.tuning`)이 사본을 하나씩 쥔다** → 한쪽만 바꾸면 로봇이 「갈 수 있다」고 답하고 가지 못한다. 한 자리에서 함께 바꾼다.
- 24 는 이탈 한도(`deviation.heading_mrad`)보다 작아야 한다(`core/probe-robot/src/path_follower.rs:244-247` 의 주석). 지금 이것을 확인하는 코드는 찾지 못했다. 겹침 검사에 넣는다.
- 21 · 22 는 리프트가 움직이는 범위 안이어야 한다. 범위를 벗어난 포트는 로봇이 일을 거절한다(`port_work.rs:1925-1930`).

### 1.3 파일에 남기는 것 — 화면에 두지 않는다

로봇 모델 설정 파일(`ModelConfig` · `config.rs:269-346`)의 절은 20 개다. 절마다 모든 칸을 세었다.

| 절 | 칸 | 까닭 |
|---|---|---|
| `robot` | `name` · `control_interval_ms` | 신원 · 실시간 주기 |
| `self_test` | `brake` · `brake_release_test` · `level_limit_deg` · `main_contactor` · `main_contactor_reclose` · `localization_motion` | 브레이크 · 안전 회로 · 기동 때의 움직임. 화면에 두는 것은 `block_work_until_tested` 하나 |
| `behavior_check.steer` | `sweep_deg` · `tolerance_deg` · `settle_ms` · `move_ms` · `switches[]` 넷 | 조향 서보와 스위치의 자리. 배선 꼬임 한계 안의 값(`steer_check.rs:34-40`). 화면에서는 켜고 끄기만 |
| `algorithms` | 셋의 `type` · `source` | 어느 알고리즘을 쓸지는 기동 때의 조립 |
| `devices[]` · `attachment` | `id` · `type` · `control` · 장치마다의 칸 | 달린 장치와 배선 · 첫 응답과 자체 시험의 시한도 장치의 값 |
| `teleop` | 단추와 축의 배정 | 조종기의 배선 |
| `realtime` | `mode` · 우선순위 넷 · CPU 둘 | 실시간 인증 |
| `simulation` | `level` · `start` · `steer_fault` | 시험용 |
| `safety_fields` | `speed_guard` 등 넷 · `sizing` 열둘 · `sets[]` | 안전 센서와 제동에 묶임(정해진 것) |
| `curve_drive` | `lateral_accel_mps2` · `join_offset_m` | 절이 있는지가 곡선을 달리는지를 정함. 옆 가속의 현장 값은 이미 화면에 있음(주행 프로필의 `lateral_accel` · `conduit.proto` `DriveAxes` 5) |
| `drive` | `kinematics` · `wheelbase_m` · `max_steer_deg` | 바퀴의 기하. 화면에 두는 것은 `brakes_without_regen` 하나 |
| `fork` | `lowered_mm` · `raised_mm` · `tolerance_mm` | 리프트의 끝 스위치와 센서의 되풀이 정밀도 |
| `precise_drive` | `line_gain` | 제어의 이득. 회전 이득과의 비가 감쇠를 정하고(`path_follower.rs:213-219`) 사람이 자로 잴 수 없음 |

**TASK-272 §6 에 없던 것 가운데 알릴 것**
- `precise_drive` 는 「속도와 거리」로만 적혀 있었다. 아홉 칸 가운데 여덟을 넣고 `line_gain` 을 뺐다.
- 배터리 **잔량** 기준 넷(20 · 15 · 8 · 3 %)도 온도와 같은 모양이다: 로봇의 안전 스레드가 받는 칸은 있으나(`core/probe-runtime/src/safety_thread.rs:64-71`) 파일에도 화면에도 없다. 정해진 적이 없으므로 이번 대상에 넣지 않았다. 온도를 잇는 길이 그대로 쓰이므로 계약의 번호 하나를 비워 둔다.
- 도킹 허용 오차의 포트마다의 값은 계약에 칸이 있으나 관제가 늘 비워 보낸다(`fleet/fleet_core/world.rs:1179`). 이번에는 모델의 값만 잇는다.

## 2. 계약

### 2.1 관제 → 로봇 (`conduit.proto`)

이미 쓴 번호: `RobotSettings` 1 · 2 / `InitRobot` 1 – 13 / `SyncRobot` 1 – 6 / `RobotAnnounce` 1 – 12 / `RobotState` 1 – 41(28 은 reserved). develop 과 로컬 가지의 커밋을 대조했고, 이 번호들과 겹치는 가지는 없다(`pulse/person-steps-in` 은 `InterruptAck` 5 만 더함). `../dot-probe-vda` 의 커밋하지 않은 고침은 **미확인**.

```proto
// Each group absent = the fleet sets none of it: the robot runs by its own model
// file. A field absent inside a group = that one value from the file.
message RobotSettings {
  DeviationLimits deviation = 1;                      // as today
  DriveSettings drive = 2;                            // as today
  StartWarningSettings start_warning = 3;
  StartUpSettings start_up = 4;
  AfterChargeSettings after_charge = 5;
  DockTolerance docking = 6;                          // the message a port's own uses
  ForkSettings fork = 7;
  PanelSettings panel = 8;
  BatteryTemperature battery_temperature = 9;
  AlarmSettings alarms = 10;
  Faces faces = 11;
  BrakingSettings braking = 12;
  PreciseDriveSettings precise_drive = 13;
  // 14 is kept for the battery charge bands.
}

message StartWarningSettings { optional uint32 standstill_ms = 1; optional uint32 warning_ms = 2; }
message StartUpSettings      { optional bool block_work_until_tested = 1; optional uint32 first_pose_timeout_ms = 2; }
message AfterChargeSettings  { optional bool contactor = 1; optional bool steer = 2; optional uint32 every_charges = 3; }
message PanelSettings        { optional uint32 long_press_ms = 1; }
message BrakingSettings      { optional bool without_regen = 1; }

message ForkSettings {
  oneof leave { uint32 leave_within_mm = 1; bool leave_at_once = 2; }
  optional uint32 wait_ms = 3;
  optional uint32 under_mm = 4;
  optional uint32 over_mm = 5;
}

// All four together, or the group is refused.
message BatteryTemperature { sint32 warning_c = 1; sint32 danger_c = 2; sint32 emergency_c = 3; sint32 low_c = 4; }

// A wrapper present with no angle is refused; the front alone is one angle of 0.
message Faces   { FaceSet transfer = 1; FaceSet charge = 2; }
message FaceSet { repeated sint32 angle_mrad = 1; }

message PreciseDriveSettings {
  optional uint32 align_urad = 1;       optional uint32 depart_urad = 2;
  optional uint32 approach_zone_mm = 3; optional uint32 creep_mmps = 4;
  optional uint32 settle_mmps = 5;      optional uint32 stop_um = 6;
  optional uint32 node_stop_um = 7;     optional uint32 arrive_offset_um = 8;
}

message AlarmSettings {
  repeated AlarmSetting codes = 1;      // sorted by code, each code once
  optional uint32 resume_hold_ms = 2;   // for every pausing code that names none
}
message AlarmSetting {
  string code = 1;
  string grade = 2;                     // named as Alarm.grade is; empty = not set
  optional uint32 debounce_ms = 3;
  AlarmStop stop = 4;                   // UNSPECIFIED = not set
  optional uint32 resume_hold_ms = 5;
  optional uint32 slow_permille = 6;    // 1 to 1000
  optional bool blocks_work = 7;
}
enum AlarmStop { ALARM_STOP_UNSPECIFIED = 0; ALARM_STOP_DECELERATE = 1; ALARM_STOP_IMMEDIATE = 2; }
```

- `docking` 은 이미 있는 `DockTolerance`(m · rad 의 실수)를 이어 쓴다. §1.1 의 9 · 10 의 정수 단위는 저장과 화면의 단위다.
- **`InitRobot.robot_settings_hash = 14`(string)를 더한다.** 로봇은 관제가 준 해시를 **그대로 되말한다**. 지금의 해시는 Rust 의 JSON 글자를 셈한 것이라(`port/handover.rs:439-459`) 다른 언어의 로봇이 같은 값을 만들 수 없다. 공개(묶음 3) 앞에 고칠 자리다. `SyncRobot` 은 이미 `hash` 를 싣는다. 비어 있으면(옛 관제) 지금처럼 스스로 셈한다.
- 전선은 타입이 있는 메시지로 한다. JSON 으로 실으면 모르는 칸 하나가 설정 전체를 거절하게 한다(같은 까닭이 `solution/fleet_drive.rs:4-8` 에 적혀 있음).
- 새 칸을 정하지 않은 설정은 해시의 글자가 지금과 같아야 한다(`port/handover.rs` 의 `hash()` 는 정한 칸만 뒤에 덧붙임). 시험으로 고정한다.

### 2.2 Solution → 관제 (`fleet.proto`)

- `RobotConfig` 의 이미 쓴 번호 = 1 – 16. **17 = `RobotModelSettings settings`**: §2.1 의 3 – 13 과 같은 칸과 번호. 두 proto 는 서로를 부르지 않으므로 메시지를 따로 둔다(`DriveAxes` 의 선례).
- `SyncFleet` 의 범위는 늘리지 않는다. 로봇 명단(`robots`)에 함께 간다. 명단의 해시(`solution/fleet_client.rs:155-190`)에 새 칸을 더해야 저장이 관제에 닿는다. 빠뜨리면 「같은 명단」으로 읽혀 **저장했는데 아무 일도 없다**.
- 관제 안의 길: `RobotDeclaration`(`fleet/runtime.rs:1415`) → 명단(`:1395-1407`) → `rebuild_settings`(`:1883-1905`) → 지금의 `InitRobot` · `SyncRobot`. 새 길이 없다.

### 2.3 「넘기지 않으면 파일의 값」

| 층 | 나타내는 법 |
|---|---|
| Solution | 저장한 JSON 에 그 키가 없음. 화면의 「비움」 |
| 전선 | 묶음이 없거나 묶음 안의 칸이 없음 |
| 로봇 | **지금 값 = 파일의 값 위에 받은 값을 덮은 것.** 받은 설정이 바뀔 때마다 파일에서 새로 셈한다. 거두면 파일의 값으로 돌아온다 |

- 셈하는 자리는 `ModelConfig` 하나로 한다: `overlaid(&RobotSettings) -> (ModelConfig, Vec<Refused>)`. 그러면 지금의 검사(`start_warning()` · `leg_tuning()` · `fork()` · `alarm_table()`)와 조립이 그대로 쓰인다.
- **로봇은 받은 설정을 디스크에 둔다**(`settings.pb` · 쓰는 법은 `robot/kept_frontier.rs` 의 `FrontierFile` 을 그대로). 까닭 셋: 첫 위치의 시한은 관제를 만나기 전에 쓰인다 · 관제가 Solution 의 인계 전이면 설정 칸을 비워 보낸다(「쥔 것을 지켜라」 · ADR-088) · 관제가 꺼진 채 켠 로봇이 파일의 값으로 돌아가면 「저장한 값이 이긴다」가 깨진다. 모델 이름이 파일과 다르거나 읽히지 않으면 버리고 파일의 값으로 켠다(기동을 멈추지 않는다).
- 이탈 한도(1)도 같은 규칙으로 바꾼다. 파일에 칸이 없으므로 거두면 감시가 꺼진다. 명단에 있는 로봇은 승격 검사(`deviation_limits_set`)가 값을 요구하므로, 실제로 꺼지는 것은 명단에서 빠진 로봇이다.
- **짐을 든 동안 미루는 것은 도킹 값뿐이다**(#656): 포크 여유 · 이재와 충전의 쪽 · 정밀 접근. 짐은 실은 때의 값으로 내린다. 나머지는 짐과 상관없이 §1 의 때에 바뀐다. 로봇을 다시 켜도 같다(#658 · 디스크에 함께 둠).
- **이탈 한도와 출발 각도는 함께 바뀐다**: 출발 각도가 기다리는 동안에는 앞의 한도를 지킨다. 좁아진 한도만 먼저 들면 로봇이 출발하자마자 이탈로 선다.

### 2.4 거절과 되말함

**로봇은 묶음마다 거절한다.** 거절한 묶음은 **파일의 값**으로 돌고(직전 값이 아니라: 다시 켠 뒤와 같아야 한다), 나머지는 받는다. 알람은 코드 하나가 묶음 하나다. **주행 설정(`drive`)만 다르다**(#652): 거절한 동안 새 일을 받지 않고 하던 일은 앞서 받은 값으로 마친다. 현장의 속도와 짐마다의 한계는 로봇의 파일에 없다. 해시는 관제의 것을 되말한다: 「받아서 읽었다」는 뜻이고, 그래서 다시 보내기가 멈춘다. 무엇을 거절했는지는 아래의 보고가 말한다.

지금 있는 것 = `RobotState.robot_settings_hash`(23 · 쥔 설정의 해시). 이어 쓴다. 모자란 것은 「무엇을 거절했나 · 무엇을 기다리나 · 파일의 값은 얼마인가」다. 상태 프레임은 1 초마다 나가므로 거기에 싣지 않고, 누적 카운터(`counters`)와 같은 꼴로 **보관되는 토픽 하나**를 둔다.

```proto
// settings (Robot -> Fleet, retained): on every connection and whenever it changes.
message RobotSettingsReport {
  string robot_id = 1;
  string boot_id = 2;
  string hash = 3;                      // of the fleet's settings this report answers
  RobotSettings in_force = 4;           // what the robot runs by now, its file's values among them;
                                        // deviation and drive left out (RobotState.drive_limits says the drive);
                                        // alarms: only the codes that differ from its catalog
  repeated SettingRefused refused = 5;
  repeated SettingWaiting waiting = 6;
}
message SettingRefused { string path = 1; string reason = 2; }   // "after_charge.contactor", "not_fitted"
message SettingWaiting { string path = 1; SettingWait until = 2; }
enum SettingWait { SETTING_WAIT_UNSPECIFIED = 0; SETTING_WAIT_STANDING = 1; SETTING_WAIT_NEXT_START = 2; }
```

- `reason` 의 낱말(닫힌 목록): `not_fitted`(장치가 없음) · `out_of_range` · `conflicts`(다른 값과의 차례 · 함께 와야 할 값이 빠짐 · 정지 등급에는 줄 수 없는 값) · `stop_lowered`(정지 등급을 낮춤) · `safety_bound`(안전 센서와 제동 · 일시정지 · 충전을 끝내는 경고를 순하게 함) · `unknown_alarm` · `unsupported`(이 로봇의 소프트웨어가 아직 듣지 않음).
- 관제는 거절이 있으면 그 로봇에 Caution 알람 하나(`robot_settings_refused` · params = `path` · `reason`)를 세운다. 일은 계속 준다(P17). 모두 사라지면 내린다.
- 토픽을 받는 자리 셋에 더한다: `report_filters`(conduit 어댑터 `src/lib.rs:889`) · `src/hub.rs:68` · `src/reports.rs:148`.
- 이재 쪽(18)과 출발 각도(24)는 관제가 도크 배정에 쓰는 사실이라, 바뀌면 로봇이 **다시 알린다**(`RobotAnnounce.drive`). 카운터의 사슬이 바뀌면 다시 알리는 선례가 있다(`mqtt.rs:619`).
- 콘솔이 읽는 자리 = 관제 `GET /robots/{id}/settings` → `{ sent, in_force, refused, waiting, takes_settings }`. 출처(파일인지 관제인지)는 `sent` 에 있고 거절되지 않았는지로 셈하므로 로봇이 따로 말하지 않는다. **`path` 와 `reason` 은 openapi 에 닫힌 목록으로 적는다**(#649 · Lux 의 청): 화면의 이름표가 빠지면 시험이 잡는다.

### 2.5 옛 로봇 · 새 관제

**계약 판(`CONTRACT_VERSION` = 7)은 올리지 않는다.** 판은 같음만 허락하므로(`port/handover.rs:268`) 올리면 아직 갱신하지 않은 로봇이 모두 새 일을 받지 못한다. 대신 이미 있는 `RobotAnnounce.software_features` 에 이름 하나를 더한다: `settings.model`. 이 칸의 뜻이 「이름이 없는 것은 시키지 않는다」이다.

| 조합 | 동작 |
|---|---|
| 새 로봇 · 새 관제 | 모두 |
| **옛 로봇 · 새 관제** | 관제는 `deviation` · `drive` 만 남긴 설정을 보내고 **그것의 해시**로 비교한다. 줄이는 함수는 하나로 두고 세 자리가 함께 쓴다: 인계 · `send_settings`(`fleet/runtime.rs:2594`) · `judge_field_reach`(`fleet/runtime.rs:2801`). 모델에 새 값이 있으면 Caution 알람 `robot_settings_unsupported`(고쳐도 듣지 않는다는 것을 숨기지 않음) |
| **새 로봇 · 옛 관제** | 새 칸이 오지 않음 = 파일의 값. 해시의 글자가 지금과 같으므로 맞는다. 새 토픽은 듣는 이가 없을 뿐이다 |
| 새 Solution · 옛 관제 | 17 번을 버림. 콘솔은 「이 관제는 로봇의 설정을 넘기지 않음」(위의 경로가 404) |
| 옛 Solution · 새 관제 | 새 칸이 없음 = 파일의 값 |
| VDA5050 로봇 | 표준에 자리가 없다. 어댑터가 해시를 말하지 않으므로 지금처럼 보내지 않는다(`robot_handover.rs` `due()` 의 `None`). 화면은 「이 로봇은 설정을 받지 않음」 |

로봇이 조각을 나누어 듣게 되는 동안(§6)은 아직 듣지 않는 묶음을 `unsupported` 로 거절한다. 이름을 조각마다 늘리지 않는다.

### 2.6 범위와 차례를 어디서 막나

한계의 표와 겹침 검사(차례 · 한 쌍 · 넷 함께)를 **포트 크레이트 한 곳**(`ports/probe-fleet-interface` 의 새 모듈 `robot_settings`)에 두고 셋이 함께 쓴다. Solution · 관제 · 로봇이 이미 모두 이 크레이트를 쓴다(`servers/solution/Cargo.toml:111` · `servers/fleet/Cargo.toml:11`).

| 자리 | 하는 일 | 어긋나면 |
|---|---|---|
| Solution(저장) | 한계 · 차례 · 알람 규칙(§3) | 422 · 저장하지 않음 |
| 관제(명단을 받을 때) | 같은 함수 | **그 로봇의 그 묶음만 빼고** 알람. 지금은 숫자 하나가 틀리면 명단 전체를 거절한다(`fleet/serve.rs:3462-3464`). 한 모델의 설정이 함대를 세우지 않게(P17) |
| 로봇(받을 때) | 같은 함수 + 파일의 값과의 관계 + 달린 장치 | 묶음마다 거절(§2.4) · **최종 판정** |

## 3. 알람마다의 설정

### 3.1 지금의 규칙과 빈 곳

카탈로그의 알람은 172 개다(`core/probe-robot/src/alarm.rs` 의 `catalog!`).

| 무리 | 수 | 화면에서 고를 것 |
|---|---|---|
| 정지 등급(Emergency 38 · Critical 12) | 50 | Emergency → Critical 로 올리기뿐. Critical 12 는 고를 것이 없음 |
| 안전 센서 · 제동에 묶인 것 | 10 | 없음(아래) |
| 은퇴(`PIO_TIMEOUT`) | 1 | 숨김 |
| 고칠 수 있는 것(Danger 18 · Warning 85 · Caution 8) | **111** | 속성 여섯 |

Warning 85 가운데 64 는 단계 시한(`PIO_TIMEOUT_RECEIVE · DELIVER · CHARGE · DOOR` × 16)이다. 화면은 넷으로 묶어 보인다. 계약은 코드마다다.

**정지 등급은 이미 두 겹으로 막혀 있다**: 파일을 읽을 때 기동을 멈추고(`ConfigError::StopLowered` · `config.rs:1285-1288`), 표 자체가 카탈로그보다 낮은 값을 무시한다(`AlarmTable::grade()` · `alarm.rs:944`).

**빈 곳 = 정지가 아닌 등급은 모두 자유다**(ADR-079 D2 「정지가 아닌 코드는 자유다」). 그 문장은 로봇을 만드는 사람이 쓰는 파일을 두고 한 말이다. 일시정지는 알람 표의 등급이 Danger 인지만 보고 걸리므로(`runtime.rs:1664`), 콘솔에 그대로 열면 다음이 된다.

- `SAFETY_FIELD_SW_PROTECTIVE`(Danger)를 Warning 으로 → 보호 필드에 들어도 서지 않고 감속만 한다. 정지 방식을 「감속 정지」로 → 필드의 길이가 최대 감속으로 그려져 있어 모자란다(`alarm.rs:126-134`). 떨림 거르기를 주면 → 그만큼 늦게 선다.
- `LOCALIZATION_LOST` 를 Warning 으로 → 위치를 잃은 채 달린다.

### 3.2 규칙

1. **정지 등급은 올리기만 된다**(정해진 것).
2. **안전 센서와 제동에 묶인 10 개는 넘겨받지 않는다**(정해진 원칙의 적용 · 거절 `safety_bound`): 안전 센서 분류의 정지가 아닌 6 개(`SAFETY_FIELD_SW_PROTECTIVE` · `SAFETY_FIELD_SET_UNCONFIRMED` · `SAFETY_FIELD_WARNING_1 – 4`) · `SAFETY_SCANNER_COMM_LOSS` · `BRAKE_FAULT` · `BRAKE_CONTROLLER_COMM_LOSS` · `BRAKE_REENGAGE_UNCONFIRMED`. 공통 재개 대기(값 4)도 이 10 개에는 **파일의 값보다 길 때만** 걸린다.
3. **일시정지(Danger) 18 개는 콘솔에서 낮추지 못한다**(§7 · 거절 `safety_bound`). 파일에서는 지금처럼 된다. **떨림 거르기를 늘리거나 정지 방식을 늦추는 것(`immediate` → `decelerate`)도 낮춘 것으로 본다**: 그만큼 늦게 서거나 길게 선다. 재개 대기는 어느 쪽으로든 바꿀 수 있다.
4. 올리는 쪽에도 함정이 있다. `FLEET_LINK_LOST`(Caution)를 정지 등급으로 올리면 무선이 끊기거나 관제가 다시 켜질 때 **모든 로봇이 한꺼번에 서고 사람이 하나씩 풀어야 한다**(P17 · P18). 이 코드는 Warning 까지만 받는다. 그 밖에는 화면이 「올리면 사람이 풀 때까지 선다」를 보인다.
5. **충전을 끝내는 경고는 주의로 낮추지 못하고, 떨림 거르기도 늘리지 못한다**(거절 `safety_bound`). 로봇은 전원 분류의 알람이 경고(Warning) 이상으로 서면 스스로 충전을 끝낸다(`AlarmTable::stops_charge` · 예외 여섯 = 잔량 구간 넷 · `CONTACTOR_OPEN_UNCONFIRMED` · `CHARGE_SOC_AHEAD`). 셀 전압이 한계를 넘었다는 경고를 주의로 낮추면 충전이 이어진다.
6. 떨림 거르기 · 정지 방식 · 재개 대기 · 감속 · 새 일 막기의 지금 규칙(정지 등급에는 줄 수 없음 · `config.rs:1291-1319`)은 그대로다.

### 3.3 강제하는 자리

- **규칙은 하나다**: `core/probe-robot` 의 `fleet_alarms::refused(표, 설정)`. 로봇과 Solution 이 저마다의 표를 주어 같은 함수를 부른다.
- **최종 = 로봇.** 자기 파일의 표로 판정한다. 로봇의 버전마다 카탈로그가 다르고, 파일이 등급을 바꿔 두었을 수 있으므로 로봇만이 정확히 안다. 표의 `grade()` 바닥은 그대로 두 번째 겹이다.
- **Solution = 저장할 때 같은 함수로 422**(#657). `core/probe-robot` 을 보통 의존성으로 쓰고, 빌드할 때의 카탈로그 기본값을 표로 준다. 카탈로그에서 뽑은 파일은 두지 않는다: 규칙과 카탈로그가 한 자리에 있으면 어긋날 일이 없고, 그 크레이트의 의존은 core 와 ports 뿐이다. 까닭은 다른 칸의 거절과 한 답에 모두 담는다.
- **화면 = `GET /robot-alarm-catalog`.** 알람마다 고를 수 있는 등급과, 등급마다 함께 정할 수 있는 값을 서버가 말한다(그 답도 `refused` 에 물어서 만든다). 화면은 규칙을 다시 적지 않는다. **고른 등급이 로봇을 세우지 않으면(`pauses` 거짓) 정지 방식과 재개 대기를 숨기고 비워서 저장한다**(#658): 서버는 그 값을 받아 주지만 로봇의 움직임은 바뀌지 않는다. 감속도 등급의 것(`grade_slow_permille`)보다 약하게는 받지 않는다. ADR-079 D6(카탈로그가 릴리즈에 딸려 옴)이 서면 표의 출처만 바뀐다.
- **관제 = 카탈로그를 모른다.** 모양만 보고 나른다. 로봇이 보고한 등급과 「일을 막음」을 그대로 읽는 것은 지금과 같다(ADR-079 D5).

### 3.4 표를 바꾸는 일이 큰 까닭 (Pulse)

차례 ⑤(#656) 앞에는 표를 기동 때 한 번 만들어 **사본이 다섯**이었다(안전 스레드 · 주행 · 관제 링크 · 설비 작업 · 에이전트에 답하는 자리). 앞의 둘은 할당이 금지된 실시간 루프다. 지금은 이렇다.

- **사본은 하나다**(`core/probe-runtime/src/judged_by.rs` 의 `JudgedBy`). 표를 힙이 없는 값으로 바꿔, 두 실시간 루프가 잠금 없이 통째로 복사해 읽는다. 놓아 줄 헌 표가 없으므로 되돌려 받는 고리도 없다. 온도(§4)와 회생(값 20)이 같은 값에 함께 든다. 값을 셈해 넘기는 자리는 관제 링크 하나이고, 설비 작업과 에이전트에 답하는 자리도 이 값을 읽는다.
- 두 루프는 한 주기 안에서 저마다 바꾼다. 그래서 **서 있고 일이 없을 때만** 바꾼다.
- **지금 서 있는 알람의 등급이 나빠지는 때만, 그 코드만 기다린다**(`servers/robot/src/fleet_link/settings.rs` 의 `stand`). 올린 등급이 서 있는 알람에 갑자기 걸리지 않게 하려는 것이다. 순해지는 것은 기다리지 않는다: 잘못 올린 등급을 그 알람이 선 채로 되돌릴 수 있어야 한다.

## 4. 배터리 온도 기준 넷

**적힌 대로다.** `SafetyMonitor::set_thermal_thresholds`(`core/probe-robot/src/safety.rs:427`)를 부르는 것은 같은 파일의 시험뿐이다(`:1615-1690`). 저장소 전체에서 그 밖의 부름은 없다. 잔량을 정하는 형제 함수는 안전 스레드가 부른다(`safety_thread.rs:3002`). 파일에도 `SafetyThreadConfig` 에도 온도의 칸이 없다.

**적히지 않은 것: 같은 온도가 세 곳에 있다.**

| 자리 | 하는 일 | 값 |
|---|---|---|
| `SafetyMonitor`(`safety.rs:297-300`) | 알람 네 등급 | 50 · 55 · 60 · −10 |
| **`DerateTable`**(`core/probe-robot/src/power_envelope.rs:74-103`) | 속도와 가속을 줄이는 비율 · 매 안전 주기에 씀(`safety_thread.rs:3063`) | > 60 또는 < −10 → **0(섬)** · > 55 또는 < 0 → 0.2 · > 50 → 0.5 · > 45 → 0.8 |
| `ThermalDemand`(`core/probe-robot/src/health.rs:231-235`) | 관제에 줄 「지켜봄 · 떼어 놓음」 | 45 · 50 · −10 |

알람만 바꾸면 이렇게 된다.
- 저온을 −20 으로: −15 ℃ 에서 감속표가 0 을 낸다 → 로봇이 서는데 **알람이 없다**.
- 인산철의 값(55 · 60 · 65 · −20 · 시험에 있는 묶음 `safety.rs:1615-1622`)으로: 57 ℃ 는 경고인데 비율은 이미 0.2 다. 기준을 올린 효과가 거의 없다.

**잇는 데 필요한 것** (Pulse · 1 – 3 은 #653 에 끝남: 타입 `BatteryTemperatureLimits` · 파일의 `[battery_temperature]`)
1. 네 값의 타입 하나를 만들고 세 곳이 함께 읽는다. 감속표의 칸은 네 값에서 셈한다: 비상 초과 · 저온 미만 = 0 / 위험 초과 = 0.2 / 경고 초과 = 0.5 / 경고 − 5 초과 = 0.8. 0 ℃ 미만 0.2 는 그대로 둔다(저온 기준과 다른 축: 충전과 방전의 화학).
2. `SafetyThreadConfig` 에 칸, 파일에 절(제안 `[battery_temperature]` 넷). 파일에 칸이 있어야 「넘기지 않으면 파일의 값」이 뜻을 가진다.
3. 넘겨받는 것은 안전 스레드 하나다(#653 에 코드로 확인). 주행이 따로 가진 `SafetyMonitor` 는 온도를 늘 상온 25 ℃ 로만 읽어 이 값과 상관없다. 온도를 재지 않는 배터리도 25 ℃ 로 읽히므로, 저온은 25 ℃ 보다 낮고 경고는 30 ℃ 이상이어야 한다.
4. 바꾸면 쥐고 있던 구간이 지워진다(`safety.rs:458`). 섰을 때 바꾸고 다음 주기에 다시 판정한다.
5. BMS 의 보호 플래그(과온 · 저온 · 열 폭주)는 이 값과 무관하게 그대로 정지다. 화면에 그렇게 적는다: 기준을 올려도 배터리가 스스로 끊는 온도는 바뀌지 않는다.

## 5. 저장과 화면

### 5.1 저장하는 자리 — JSON 칸 하나

`robot_models.robot_settings jsonb NOT NULL DEFAULT '{}'`(마이그레이션 `0018`). 주행 프로필(`drive_profile` · `0001_baseline.sql:1054`)과 같은 꼴이다.

| 까닭 | |
|---|---|
| 하나하나를 묻는 SQL 이 없음 | 통째로 관제에 간다. 승격 검사가 읽는 칸(이탈 한도 · 크기)은 지금처럼 자기 칸에 남음 |
| 「비움」이 키의 없음 | 칸 30 개에 NULL 을 두는 것과 뜻이 같고, 알람(코드마다의 줄)은 어차피 칸이 될 수 없음 |
| 값이 늘어도 마이그레이션이 없음 | 다음 값(잔량 기준 등)은 타입에만 더함 |
| 타입은 잃지 않음 | §2.6 의 타입으로 읽어 검사하고 **다시 쓴 것**을 저장(`solution/entities/drive_limits.rs:26-50` 의 선례 · 모르는 키는 거절) |

**자기 경로를 준다**: `GET · PUT /robot-models/{id}/robot-settings`. 로봇 모델의 저장(PUT)은 줄 전체를 바꾸므로(`solution/entities/robot_models.rs:672-683`), 거기에 넣으면 이 칸을 모르는 화면이나 스크립트가 저장할 때마다 설정이 지워진다. 운반물의 노출 한도에서 이미 겪은 일이다(TASK-272 §4). 운반물별 한계의 경로가 선례다(`drive_limits.rs:83-88`). 저장 뒤에는 같은 다시 보내기(`resync_running_solutions`)를 부른다. 응답은 값과 함께 한계와 코드의 기본을 준다(S1 의 `min_` · `max_` · `default_` 와 같은 꼴). 권한 = 관리자. **`PUT` 은 `If-Match` 로 동시 편집을 막는다**(412 · 로봇 모델의 저장과 같음): 통째로 바꾸는 저장이라 두 사람이 함께 고치면 한쪽이 조용히 지워진다. 한계와 기본의 단위는 §1 의 것(ms · µm · µrad …) 그대로이고, 보이는 단위는 화면이 바꾼다.

### 5.2 화면의 묶음 (Lux 가 정할 것의 입력)

| 묶음 | 값 | 누가 |
|---|---|---|
| 출발 경고 | 1 · 2 | 사람 |
| 일시정지와 알람 | 4 · 알람 표 | 사람 |
| 충전 뒤 점검 | 5 – 7 | 사람 |
| 도킹과 이재 | 9 – 12 | 사람 |
| 켤 때 · 리셋 | 3 · 8 · 13 | 사람 |
| 배터리 온도 | 14 – 17(넷 함께 · 비우면 넷 모두 비움) | 사람 |
| 모델의 구조(접어 둠) | 18 – 22 | 모델을 만드는 사람 |
| 정밀 접근(접어 둠) | 23 – 30 | 모델을 만드는 사람 |

- 빈칸은 「비움 = 로봇 파일의 값」이고, 파일에도 없을 때의 기본을 곁에 흐리게 적는다. **로봇이 지금 쓰는 값은 모델 화면이 아니라 관제의 로봇 팝업에서 보인다**(#649 · Lux 의 안): 기준정보 화면은 실시간 값을 두지 않고, 모델 하나를 여러 솔루션이 쓴다.
- 로봇 상세에 「설정」: 보낸 값 · 지금 값 · 거절과 까닭 · 기다리는 것(「일이 끝나면」 · 「다시 켜면」).
- 사람에게 보이는 단위는 초 · mm · 도 · ℃.
- `robot_settings_undelivered` 의 문구(세 언어 · `client/src/locales/*/fleet.json:372`)는 이탈 한도만 예로 든다. 함께 고친다.

## 6. 조각 나누기

앞의 조각이 develop 에 있어야 뒤가 합쳐진다. 규칙 2(듣지 않는 칸을 두지 않는다) 때문에 화면은 그 묶음을 로봇이 듣게 된 뒤에 합친다. 아래의 차례는 S2 안의 순서다.

| 차례 | 내용 | 자리 | 합칠 수 있는 끝 |
|---|---|---|---|
| ① | **계약과 공통 타입**: conduit · `fleet.proto` · 포트 타입 · 한계의 표와 검사 · 묶음마다의 거절 · 해시 되말하기 · 보고 토픽 · `settings.model` · 옛 로봇에 줄여 보내기 | Forge | 새 칸을 정하지 않으면 해시가 지금과 같음 · 옛 로봇에 새 값이 있어도 다시 보내기가 없음 · 틀린 묶음이 있어도 인계가 끝남 |
| ② | **로봇의 바탕 + 「바로」 바뀌는 값**: 파일 위에 덮기 · 디스크에 두기 · 보고 · 거절 · 값 1 · 2 · 5 · 7 – 13 | Pulse | 넘긴 값으로 움직임 · 거두면 파일의 값 · 다시 켜도 남음 · 관제가 없어도 남음 |
| ③ | **저장과 전달**: 마이그레이션 · 경로 · 명단과 해시 · 관제의 알람 둘 · `GET /robots/{id}/settings` | Forge(②와 나란히) | 저장 → 로봇까지 이어진 시험 · 저장이 다른 칸을 지우지 않음 |
| ④ | **화면 1**: 묶음 넷(출발 경고 · 충전 뒤 점검의 컨택터 · 도킹과 이재 · 켤 때와 리셋). 같은 묶음의 3 · 6 은 ⑤ · ⑦ 뒤에 더함 · 로봇 상세의 「설정」 | Lux | 저장하고 다시 열어 남음 · 거절과 기다림이 보임 |
| ⑤ | **안전 스레드로 넘기는 길 + 알람 표 + 온도**: 값 3 · 4 · 14 – 17 · 20 · 알람 속성 여섯 | Pulse | 도는 중에 바꾸지 않음 · 두 루프의 등급이 같음 · −15 ℃ 에서 알람 없이 서지 않음 |
| ⑥ | **카탈로그의 경로와 알람 규칙의 저장 검사** → **화면 2**(알람 표 · 온도) | Forge → Lux | 정지 등급을 낮추면 422 · 로봇에 바로 넣어도 거절 |
| ⑦ | **모델을 만드는 사람의 값**: 6 · 18 · 19 · 21 – 30 · 다시 알리기 → **화면 3** | Pulse → Lux | 도킹 판정과 주행이 같은 값 · 이재 쪽을 바꾸면 관제의 배정이 따라감 |

- 급한 것(Master 의 출발 경고 · 이월 B100)은 ① – ④ 에서 끝난다. ⑤ 와 ⑦ 은 서로 기다리지 않는다.
- robot-sim 은 같은 로봇 서버를 쓰므로(`servers/robot-sim/src/main.rs:375`) 따로 할 일이 없다. 데이터 디렉터리를 주지 않는 판에서는 디스크에 두지 않는다. VDA 가상 로봇은 대상이 아니다.
- 고칠 결정 문서(합칠 때): ADR-088(범위의 칸 · 묶음마다의 거절 · 디스크 · 보고 토픽) · ADR-079 D2(콘솔에서 되는 것과 파일에서 되는 것 · 표를 도는 중에 바꿈) · ADR-005(온도 기준과 감속표가 같은 값) · 이월 B100 을 닫음.

## 7. 정한 것과 물은 것

| 무엇 | 정한 것 | 까닭 | 틀리면 드는 비용 |
|---|---|---|---|
| 출발 경고를 콘솔에서 끄기 | 못 끔(1 – 30 초). 끄는 것은 로봇의 파일에서만 | 곁의 사람에게 알리는 장치가 저장 한 번으로 그 모델의 모든 로봇에서 사라지면 안 됨 | 하한 하나 |
| 배터리 온도의 한계 | 비상 65 ℃ · 저온 −20 ℃ 까지 | 저장소에 있는 인산철의 묶음까지만 엶. 다른 배터리는 자료를 보고 넓힘 | 한계 둘 |
| 일시정지(Danger) 알람 18 개를 콘솔에서 감속으로 낮추기 | **정함 · Master #657 · 콘솔에서는 못 낮춤**(올리기만) | 위치를 잃은 채 달리는 식이 됨. ADR-079 D2 「정지가 아닌 코드는 자유다」를 콘솔에 한해 좁힌다 | 규칙 한 줄 |

## 8. 확인하지 못한 것

- 아무것도 실행하지 않았다. 해시의 어긋남, 인계 전체가 버려지는 것, −15 ℃ 에서 알람 없이 서는 것은 **코드를 읽은 결론**이다. ① 과 ⑤ 의 첫 시험으로 재현한다.
- proto 번호는 ① 을 시작할 때 다시 센다(12-26 에는 겹치는 가지가 없음).
- 화면 제안 범위(「제안」이라고 쓴 숫자)는 현장이나 실측의 근거가 없다. 특히 정밀 접근(23 – 30)은 ADR-089 가 「모델마다 재서 정한다」고 했다. 넓게 잡아 두고 막는 일은 차례의 검사에 맡겼다.
- 이재 쪽을 도는 중에 바꾼 뒤 관제가 이미 배정한 일을 어떻게 다루는지는 따라가 보지 않았다. 로봇이 섰을 때만 바꾸고, 받은 일은 로봇이 다시 판정해 거절한다는 데 기댔다.
- 위치를 잃은 로봇을 등급 말고 따로 세우는 장치가 더 있는지는 주행의 일시정지 경로(`runtime.rs:1664` · `control_thread.rs:848-849`)까지만 보았다.
- 알람의 수(172 · 50 · 111)는 카탈로그 원문을 스크립트로 센 것이다. 번호가 붙은 줄만 세었다.
