# 시뮬레이션 배속 — 시계 사실과 후보 (설계 메모)

> 상태: **메모(#472 · 메인)** — 결정 아님 · 구현 = 대수별 안정화 기준 뒤(TASK-220 S4 · Master #472 「권장대로 하자」). 배속의 주인 Task = **TASK-052 ①**(결정론 · 배속 · SIM-003 · ADR-070 결정 12 · 13 · ADR-101 이 거는 곳). 조사 = #472 analyst-agent(읽기 전용 · 빌드 없음 · 집계 = 정규식 · 시험 코드 제외).

## 1. 지금 배율을 읽는 곳

- **관제만 시뮬 시계가 있다** — `probe-clock::SimClock`(`core/probe-clock/src/clock.rs:11`) · 틱마다 200 ms 를 더하고 `wall_ms = 200 / rate` 만큼 잔다(`servers/fleet/src/serve.rs:645-664`). 늦은 틱은 따라잡지 않는다(`serve.rs:468-474`) → 과부하면 관제 시뮬 시간이 실제보다 뒤처진다. `set_rate` · `pause` 입구는 시험 하나만 부른다(`fleet_core.rs:7075-7097` · `:31962`) — 환경변수 · gRPC · WS 어디에도 없다.
- **order-sim 은 따로 배율** — 100 ms 마다 실제 경과 × `rate` 를 누적(`servers/order-sim/src/bin/serve.rs:979-1004`) · 값 = Solution `simulation_jobs.rate` → `SimulationSnapshot.rate`(`proto/ordersim.proto:41` · ADR-043).
- **로봇 런타임 · robot-sim · 가상 장치 = 모두 실제 단조 시계**, 바꿔 끼울 자리가 없다. 예외 하나 = PIO 가상 설비 `EquipmentWorld::with_clock`(시험만 씀).

## 2. 한 줄기 안에 두 시계가 섞여 있다 (관제)

| 시뮬 시간(배율을 따름) | 실제 단조 시계(배율을 안 따름) |
|---|---|
| 충전 재시도 5 – 30 분 · 주행 정체 30 s · 혼잡 가중 3 s · 통신 위험 5 분 · `CHARGE_NOT_RISING` 10 분 · `TRIP_STALL` 3 분 · `ENDED_TASK_GRACE` 5 s | 오프라인 10 s · 응답 대기 15 s · ack 시간 초과 · 래치 재전송 1 s · 인계 재전송 5 s · 짧은 알람 유지 1 s · 로봇별 Actor 폴링 · 이중화(lease · witness · ledger · pair = 실제 시계로 남아야 함) |

로봇 쪽 판정 시간도 모두 실제 시계다: 제어 주기 20 ms(물리 `delta` = 실제 경과 · 주기 2 배에서 잘림 `control_thread.rs:674-693`) · 안전 스레드의 충전 · PIO 단계 시간 초과 · 로봇 서버 `UNCONFIRMED` 15 s · `LINK_LOST_AFTER` 3 s · PIO 작업 1 s 대 문턱 · 가상 배터리(읽을 때마다 = 장치 주기 50 ms 의 실제 걸음) · 리프트 · 컨베이어 보간 · robot-sim 세계 20 ms · 신호 필드 100 ms.

## 3. 프로세스 사이를 건너는 시각 (새면 깨지는 곳)

- MQTT 헤더 시각(`chrono::Utc::now`)을 관제가 자기 벽시계와 비교한다(`readiness.rs:178-190` · 오류 5 s 가 180 s 이어지면 새 일 금지) → **배율 시각이 헤더로 새면 로봇이 일을 못 받는다**. 헤더 · 기록 시각은 실제 벽시계로 남겨야 한다(도메인 원칙 P6).
- 원장 기한은 시뮬 · 벽시계를 함께 저장하고 재시작 때 배율로 환산한다(`order_manager.rs:233-324` · 배율 2 시험 있음).
- 콘솔은 정렬 · 타임라인에 `sim_time_ms`, 표시에 `wall_ms` 를 쓴다.

## 4. 후보 (결정 아님)

- **A. 프로세스마다 「배율 단조 시계」 하나를 주입** — `MonoTime::now` · `sleep_until` · `TickTimer::begin` · 장치 sleep · 가상 장치 `epoch` · 로봇 서버 tokio 시간 · 관제의 실제 시계 판정 ≈ 20 곳 + 로봇 · 장치 · robot-sim · conduit ≈ 150 곳. 위험 = ① 계산 시간은 줄지 않음(제어 20 ms → 실제 10 ms · 300 대 × 스레드 · 관제 틱 실제 100 ms) ② `tick_span` 2 배 상한과 겹침(지터에 시간이 사라짐) ③ 실제 시간 감시(`TickStats` · 감독자 · `rt_late`)를 어느 시계로 둘지 ④ 라이브러리 안 시간 초과(rumqttc keepalive · tonic)는 실제 시계로 남음 ⑤ 헤더로 새면 §3 이 깨짐 ⑥ 실물 배포에서 켜지면 안 됨(선례 = 기능 게이트 `insecure-plaintext` · `dev-schedule`).
- **B. robot-sim 을 가상 시계 한 스레드의 고정 스텝으로** — probe-robot 은 이미 `delta_ms` 를 받는 sans-IO 라 가능 · 결정론(SIM-003)도 얻음. 위험 = ADR-070 결정 13 「로봇 서버와 같은 스레드 구조」를 되돌림 · 장치 · 로봇 서버 tokio 작업은 여전히 실제 시계.
- **C. 물리 값만 배율(속도 · 가속 · 리프트 · 배터리 × 2) + 관제 rate 2** — 코드는 가장 적다. 위험 = 같은 판이 아님(제동 거리 ∝ v² · 안전 필드 · 충돌 판정이 달라짐) · 로봇 · 관제의 실제 시계 문턱은 그대로 → **배속 판정의 대조군이 될 수 없다**.
- 배율 값의 자리 = Solution `simulation_jobs.rate`(이미 「판의 실행 설정」) → order-sim 뿐 아니라 관제 · robot-sim 에도 같은 값을 내려야 한다.

## 5. 착수 때 먼저 정할 것

1. A 냐 B 냐(C 는 판정용으로 부적합) — 결정론을 함께 얻는 B 와 실물 구조를 지키는 A 의 교환. 알고리즘 · 구조 방향이므로 Master 승인.
2. 실제 시계로 남길 무리(이중화 · 헤더 · 기록 · 라이브러리 시간 초과)의 목록을 확정.
3. 실물 빌드에서 배율이 켜질 수 없게 하는 장치(기능 게이트 + 실물 바이너리 시험).
4. 판정 = 같은 조건(솔루션 버전 · 적용 정책 · 빌드 종류)의 1 배속 ↔ 2 배속 짝 · 기준 = 같은 조건 1 배속 둘의 흔들림 폭. 계산 시간 몫(관제 틱 넘침 · `core.allocate`)을 함께 적는다.

## 확인 못 한 것

로봇 쪽 `Duration` 상수 전수 목록 · 배율 2 에서의 계산 시간 실측 · 정규식에 안 잡힌 래퍼 호출(`MonoTime::now` 4 곳 등).
