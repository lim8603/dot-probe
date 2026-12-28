# TASK-213 S0 — 가상 로봇 원인 주입 계약 (#352 · ADR-101)

> 근거 = [ADR-101](../adrs/ADR-101.md) D1 · D5 · D6 ·
> ADR-093 D2 · D3 B · ADR-070 결정 16 · order-sim 입구 선례(`servers/order-sim/src/http.rs`). 범위 = **로봇 몸 안의 원인**만(세계의 원인 = TASK-164).

## 1. 입구

| 항목 | 값 |
|---|---|
| 프로세스 | `robot-sim-serve`(솔루션마다 하나 · ADR-101 D4). `robot-serve` 에는 두지 않는다 |
| 주소 | `ROBOT_SIM_HTTP_ADDR` · 기본 `127.0.0.1:21111`(ADR-057 범위 · 관리 피어 21101 옆). 루프백 묶음은 보호가 아니다 — 인증이 보호다 |
| 인증 | `Authorization: Bearer <fleet_token>` — `token_type = fleet_access` 만(ADR-029 Am.1) · 서명 키 = `JWT_SECRET`(관제 · order-sim 과 같은 값) · 키 없으면 기동 거부 |
| 권한 | `Developer` · `Administrator`(order-sim `SIMULATION_ROLES` 와 같은 목록) · 그 밖 = 403 · 토큰 없음 · 잘못됨 = 401 · **인증 없는 경로 없음** |
| 몸 | JSON · 알 수 없는 키 거절 |

검증 코드는 order-sim 의 `TokenVerifier` 와 **같은 규칙**을 쓴다(지금 세 서버가 같은 판정을 각자 들고 있다 — 공용 크레이트로 뽑는 것은 넷째가 생길 때).

## 2. 경로

| 메서드 · 경로 | 하는 일 | 답 |
|---|---|---|
| `GET /robots` | 로봇마다 `robot_id` · 모델 이름 · 걸린 원인 목록 · 이 모델이 받는 원인 목록 | 200 |
| `GET /robots/{robot_id}/causes` | 걸린 원인 목록(원인 · 인자 · 건 시각) | 200 · 404 |
| `PUT /robots/{robot_id}/causes/{cause}` | 원인을 건다(몸 = 인자). **같은 원인을 다시 걸면 인자를 바꾼다**(멱등) | 204 · 404 로봇 없음 · 409 이 모델에 그 장치가 없음 · 422 인자 |
| `DELETE /robots/{robot_id}/causes/{cause}` | **고침** — 원인을 걷는다. 걸려 있지 않으면 그대로 204 | 204 · 404 |
| `POST /robots/{robot_id}/reset` | **사람의 리셋** — 가상 패널의 리셋 버튼을 한 번 누른다(누름 · 뗌) | 204 · 404 |

- 시각은 시뮬레이터의 벽시계(ms). 건 원인은 고칠 때까지 남는다(시간이 지나 저절로 걷히지 않는다 — 걷힘은 시간표의 몫).
- 한 대를 새로 세우는 조작(`POST /robots/{id}/restart` · ADR-070 결정 16)은 이 계약의 자리만 잡고 S1 뒤로 둔다.

## 3. 원인 어휘 (로봇 몸 안)

원인은 **가상 장치의 입력**으로만 들어간다(ADR-093 D2 · ADR-101 D5). 장치는 원인이 걸린 동안 그 값을 내고, 런타임 · 관제는 장치가 낸 값만 본다.

| 원인 | 인자 | 장치가 내는 것 | 기대 판정(현재 카탈로그 · 참고) |
|---|---|---|---|
| `estop_pressed` | — | 안전 스캐너 · E-Stop 입력 = 눌림 | E-Stop · 래치 — **고침(뗌)만으로 풀리지 않고 리셋을 기다린다** |
| `field_breach` | `field` = `protective` \| `warning` | 장애물 없이 스캐너가 그 필드 침범을 보고(**센서 고장 시험** · ADR-101 D2) | 보호 = 정지 · 경고 = 감속 |
| `brake_stuck_released` | — | 브레이크가 체결 명령에 체결 확인을 내지 않는다 | 체결 미확인 알람 |
| `contactor_welded` | — | 주 접촉기가 열림 명령에도 닫힘으로 읽힌다 | 용착 알람 |
| `bms_fault` | `kind` = `over_temperature` \| `cell_voltage` \| `sensor_fault` | BMS 보호 플래그 · 텔레메트리 | BMS 알람(등급 = 카탈로그) |
| `bms_silent` | — | BMS 프레임이 끊긴다 | BMS 무응답 |
| `device_silent` | `device` = 장치 역할 이름 | 그 장치 읽기 = 시한 초과(`DeviceError::Timeout`) | 장치 무응답 |
| `device_disconnected` | `device` | 그 장치 = 접속 끊김(`NotConnected`) · 재접속 시도는 실제 경로대로 | 장치 끊김 |
| `fleet_link_lost` | `mode` = `cut`(기본) \| `silent`(TASK-251 B5) \| `deaf`(#483) | `cut` = 로봇의 관제 브로커 연결을 끊고, 걸린 동안 다시 붙지 못하게 한다 · `silent` = 연결은 두고 새 연결도 받되 양쪽 모두 아무것도 흘리지 않는다(무선이 사그라든 것처럼 — 붙잡은 바이트는 다시 열리면 온전히 지나감) · `deaf` = 관제 → 로봇 쪽만 붙잡고 로봇의 보고는 관제에 닿는다(무선 하향만 사그라든 꼴 · keepalive 응답도 붙잡혀 5 – 10 s 뒤 로봇이 끊김을 알아챔) | 관제 쪽 통신 두절 · 로봇 쪽 링크 알람 `FLEET_LINK_LOST`(3 s · `cut` = 곧바로 알아챔 · `silent` = keepalive 로 5 – 10 s 뒤) |
| `switch_position` | `position` = `auto` \| `manual` \| `maintenance` | 운전 스위치 위치 | 모드 전환 |
| `tilt` | `roll_deg` | IMU 기울기 | 수평 판정 |
| `soc_jump` | `by` = 0 초과 1 이하(SoC 몫) | BMS 가 읽는 SoC 만 `by` 만큼 높게 낸다(1 에서 막힘) · 팩의 실제 충전량 · 전압 · 전류는 그대로 — 추정이 어긋난 BMS | 충전 중 로봇 `CHARGE_SOC_AHEAD`(Warning · 모델에 `capacity_ah` 가 있을 때 · ADR-085) · 관제 `robot_charge_soc_jump`(`by` ≥ 0.10) · 충전은 이어짐 |
| `charger_no_current` | — | 충전기가 붙어 BMS 는 충전 중으로 읽지만 전류 0 · SoC 가 오르지 않는다 | 로봇 `CHARGE_NO_CURRENT`(30 s) · 관제 `soc_not_rising`(10 분) |
| `speed_cap_unheeded` | `mode` = `echoed`(기본) \| `silent`(T8 S3 · #529) | 시험 전용 · 이 원인만 장치 입력이 아니라 로봇의 관제 링크 안에 들어간다(상한을 따르는 장치가 없다) · `echoed` = 받은 상한을 메아리로 말하되 주행에 넘기지 않는다 · `silent` = 메아리도 하지 않고 넘기지도 않는다 · 걸기 전에 받은 상한은 받은 그대로 · 고치면 다음 상한부터 따른다 | 관제 `traffic_speed_cap_unheeded`(T8 S3) |
| `scan_unreadable` | `times`(1 이상 정수 · 없으면 고칠 때까지) | 짐 라벨 리더의 읽기가 `times` 번 아무것도 찾지 못한다. 다 쓰면 원인이 저절로 걷힌다 | 알람 없음 · 로봇은 다시 찍고, 횟수를 다 쓰면 받기는 끝나되 `last_scan.id` 가 빈다(판정은 관제 · ADR-115 D6) |
| `scan_other_id` | `id` | 짐 라벨 리더가 어느 짐이든 그 id 로 읽는다 | 알람 없음 · `last_scan.id` = 그 id(뒤바뀐 짐의 판정은 관제 · ADR-115 D5) |

- `device` 이름 = 모델 파일의 장치 역할 이름(S1 이 목록을 `GET /robots` 의 「받는 원인」으로 낸다). 모델에 없는 장치 = 409.
- 기대 판정 칸은 시험이 확인할 것이지 이 계약이 정하는 것이 아니다 — 등급 · 해제는 ADR-079 카탈로그가 정본이다.
- **인지**(`PERCEPTION_TARGET_DETECTED`)의 원인은 세계의 장애물이다(TASK-164 S3). 장애물 없는 인지 오탐은 지금 어휘에 넣지 않는다(인지는 장치가 아니라 알고리즘이다).

## 4. 고침 · 리셋 (ADR-101 D6)

- `DELETE` = 원인을 걷는다. 장치가 정상 값을 다시 낸다. 알람이 내려가는지는 해제 규칙(ADR-079 Am.10 · Am.11)이 정한다.
- `reset` = 사람이 로봇의 리셋 버튼을 누른 것과 같다. 래치된 정지(E-Stop 등)는 원인이 걷힌 뒤 리셋으로 풀린다. 원인이 남은 채 리셋하면 원천이 다시
  세운다(Am.11).
- 지금 조립(`servers/robot/src/factory.rs`)이 가상 패널 버튼 · IMU 기울기 핸들을 만들고 버린다 → S1 이 조립 결과로 내준다. 그 전까지 가상 로봇은
  E-Stop 뒤 돌아올 길이 없다.

## 5. 시간표 표기 (TASK-211 이 쓴다)

```toml
[[inject]]
at_s = 120          # scenario clock, seconds
robot = "r-07"
cause = "bms_fault"
params = { kind = "over_temperature" }
fix_at_s = 300      # optional: DELETE at that time
reset_at_s = 310    # optional: POST reset at that time
```

같은 어휘 · 같은 경로를 시간에 맞춰 부른다. 실행기는 제품 설치본 밖의 시험 도구다(ADR-093 D6).

## 6. 조각

| 조각 | 몫 | 내용 |
|---|---|---|
| S1 | Pulse | 가상 장치마다 원인 상태(`Arc<Atomic*>` 공유 상태 · 시험의 `TestScanner` 패턴) · 조립이 원인 핸들 · 패널 버튼 · 기울기를 내줌 · `robot-sim-serve` 입구(§1 · §2) · 원인마다 시험 하나(걸면 판정 · 걷으면 해제 · 리셋) · **인지 무응답 알람**(인지가 계속 실패하거나 멈추면 알린다 — 무언정지 금지 · 등급 = Warning, 계속 주행) |
| S2 | 메인 + Pulse | TASK-211 시간표에서 §5 표기 |
| S3 | Lux + Forge | 가상 로봇 화면(TASK-163) — 로봇마다 원인 걸기 · 고치기 · 리셋 |
