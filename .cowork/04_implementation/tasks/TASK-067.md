# TASK-067 — 실3프로세스 실기동 / 오케스트레이션

| 항목 | 값 |
|---|---|
| 상태 | **슬라이스 A + B Done (#164)** — A: Fleet+Solution+order-sim 3 실 프로세스 mTLS+실DB 주문 왕복(`run-local-stack.ps1`). B: conduit `MqttConduitAdapter` 를 fleet-serve 에 배선(임베디드 rumqttd 브로커) + 신규 `conduit-robot` 실 아웃오브프로세스 로봇이 MQTT 로 **작업 할당 왕복** + **Fleet 재시작 → 동일 결과** 실증. 잔여 = Solution-주도 SyncSimulation 경로 · TASK-170 mid-task 영속 복구 · 경화(A F1/F2) |
| 담당 | Forge |
| Milestone | MS-005 + MS-008 |
| Intent | INT-002 · INT-006 · INT-007 |
| 선행 | 전송 B 확정(ADR-052 §D6) · conduit Phase 2 코어(#163, TASK-171) · TLS/mTLS(ADR-041) · OTA 서명(TASK-149) |
| ADR | **ADR-053** (브로커 배치 = Fleet 내장, 슬라이스 B) · 슬라이스 A 는 오케스트레이션(새 결정 없음) |

---

## 배경

conduit Phase 2 코어가 #163 에서 닫혔다(§D2 충실도 전량 + adapter I/O 스레드). 남은 유일한 잔여가
**실3프로세스 실기동** — 그동안 게이트·tracer 는 그린인데 "자기가 안 띄운 프로세스" 조합(#143 교훈)이나
config(코드 아님) 문제는 실기동에서만 드러났다. 이 Task 는 출하 바이너리 3개를 실제 프로세스로 올려
**주문 하나가 나갔다 완료로 돌아오는** 것을 실 DB + 실 인증서(mTLS)로 실증하고, 그 기동을 반복 가능한
형태로 굳힌다.

## 슬라이스 A — 기존 3서버 실기동 왕복 (Master 결정, #164)

Master 결정(AskUserQuestion): 첫 슬라이스 = **A(기존 3서버)**. 아직 설계되지 않은 브로커 배치 결정 없이
가장 큰 이월 클러스터(TASK-064/066/160 의 "실 3서버 왕복 + 인증서")를 discharge 하고 다운스트림을
de-risk 한다. B(conduit MQTT 로봇)는 후속.

### 기동 계약 (실사)

| 프로세스 | 바이너리 | 빌드 | 포트 | 필수 env |
|---|---|---|---|---|
| Solution | `solution-serve` | default (no `insecure-plaintext`) | HTTP `8080` · agent `47420` · fleet-signal `47421` | `DATABASE_URL` · `OTA_PUBLIC_KEY`(64hex Ed25519) · `JWT_SECRET`(≥32B) · `PROBE_TLS_CERT/KEY` |
| Fleet | `fleet-serve` | `--features serve` | gRPC `51061` · WS `8081` | `JWT_SECRET` · `WORLD_IR_PATH` · `PROBE_TLS_CERT/KEY` · `PROBE_TLS_CLIENT_CA`(→mTLS) · `REDIS_URL`(opt) |
| order-sim | `order-sim-serve` | `--features serve` | HTTP `41071` · gRPC `41081` · peer `41091` | `JWT_SECRET` · `FLEET_GRPC_URL`(https) · `PROBE_TLS_CERT/KEY` · `PROBE_TLS_CA` · `PROBE_TLS_CLIENT_CERT/KEY` · `ORDER_SIM_SCHEDULE`(fallback drive) |

- **TLS 게이팅** = `insecure-plaintext` feature **부재**. 빌드에서 빼고 `PROBE_TLS_*` 제공 → 실 mTLS
  (런타임 스위치 아님, ADR-041). 로컬 평문은 `insecure-plaintext` feature.
- **OTA 키**: `solution-sign-package keygen --out <FILE>` → PUBLIC hex 를 `OTA_PUBLIC_KEY` 로 (실제
  Ed25519, 가짜 아님).
- **인증서**: `deploy/certs/*` (SAN = `localhost`+`127.0.0.1`, 2027-09 만료). 발급 = `probe-cert-issue`.

### 실증 (verify-by-running, #164)

3개 프로세스 mTLS + 실 DB 기동 → order-sim 이 `demo-order-schedule.json` 4예약을 10× 로 발행.
Fleet 의 Redis 이벤트 스트림(`probe:fleet:events`)이 왕복 전 생애주기를 실었다:

| 이벤트 | 의미 |
|---|---|
| `OrderReceived` | Fleet 이 order-sim 의 클라 인증서를 받고(mTLS) 주문 admit — `publish OSIM-*` 는 `body.success` 일 때만 찍힌다(거부면 `fleet refused`, mTLS 실패면 `submit failed`) |
| `MissionStarted` | 미션 생성·시작 |
| `TaskStarted`/`TaskCompleted` | 스텁 로봇 실행 |
| **`OrderCompleted` / `MissionCompleted`** | **주문이 나갔다 완료로 돌아옴** |

(발행 수 ≫ 완료 수 = 10× 발행이 2대 스텁 로봇 처리량 초과 → 문서화된 큐 발산, 실패 아님.)

### 오케스트레이션 산출물

`deploy/run-local-stack.ps1` (PowerShell 5.1) — preflight(도커 헬스) → 빌드(mTLS 변형) →
OTA 키/JWT(gitignored `storages/local-stack/`) → Solution→Fleet→order-sim 순차 기동 → 크립 출력.
`-Plaintext`(무인증서 dev) · `-NoBuild` · `-Stop`(PID 로 정지) · `-Rate`/`-Seed`.

## 발견 (실기동에서만 — 후속/경화)

- **F1 — Windows ephemeral 포트 충돌** (재현): order-sim 기본 포트 `51071/51081/51091` 와 Fleet
  `51061` 이 Windows 동적/ephemeral 범위(49152–65535) 안에 있어, 머신의 아무 아웃바운드 연결이
  그 포트를 source 로 배정받으면 이후 리스너 bind 가 `WSAEADDRINUSE(10048)` 로 실패한다(51071 에서
  실제 발생·CLOSE_WAIT 소켓이 물고 있었다). 슬라이스 A 완화 = order-sim 을 범위 밑(`41071/41081/41091`)
  으로. **후속 결정(Master)**: 서비스 포트 전체를 49152 밑으로 이전할지(콘솔·README 기본 동반 변경) —
  리포 전역 기본 변경이라 유보.
- **F2 — agent/fleet-signal 표면 mTLS 미강제**: Solution 의 agent 표면(47420)·fleet-signal 표면
  (47421)이 `PROBE_TLS_CLIENT_CA` 없이 TLS 로만 떠 `mutual=false` 경고("our CA 를 믿는 무엇이든
  호스트 상태를 원장에 쓰거나 릴리즈를 내려받을 수 있다"). 프로덕션은 클라 인증서 요구가 맞다 —
  슬라이스 A 범위 밖(경화 후속).

## 슬라이스 B — conduit MQTT 로봇 실배선 + 브로커 배치 (Master 결정, #164)

Master 결정(AskUserQuestion): 브로커 배치 = **Fleet 내장(rumqttd)** ([ADR-053](../03_design_artifacts/adrs/ADR-053_Conduit_MQTT_Broker_Placement.md)). 착수 실사: fleet-serve 는 인프로세스 `StubAdapter` 만 물고, conduit 어댑터는 크레이트 tracer 에만 있었다(어느 서버도 안 문다).

### 배선

- **fleet 크레이트**: `rumqttd`(verify-client-cert) + `probe-fleet-interface-conduit` 를 `serve` feature 정규 dep 로 승격(그동안 dev-dep). `start_conduit_broker`(`CONDUIT_MQTT_LISTEN` 시 임베디드 rumqttd 전용 스레드, 리스너 뜰 때까지 블록) + `wire_conduit_robots`(각 `CONDUIT_MQTT_ROBOTS` uuid 를 `MqttConduitAdapter::connect`→`RobotSession::new`→`register_robot`, StubAdapter seam 미러). 기본(env 미설정)=stub 만, 회귀 0. `FLEET_STUB_ROBOTS`(기본 2, 0=순수 conduit 플릿).
- **로봇 프로세스**: 신규 `conduit-robot` bin(conduit 크레이트) = `MqttConduitRobot::serve` — 브로커에 붙어 cmd 구독·accept/reject ack·`executing_task` 보고. env `CONDUIT_ROBOT_ID`·`CONDUIT_BROKER_HOST/PORT`·`CONDUIT_ROBOT_START_X/Y/THETA`.
- **어댑터/로봇 보강**(conduit 크레이트): ① 로봇 **초기 idle 상태 보고**(fleet 는 들어본 로봇만 스케줄 → 없으면 교착) · ② 상태 **retain=true**(누가 먼저 붙든 last-known 전달) · ③ **끈질긴 (재)연결**(초기 재시도 + rumqttc 자동 재연결 + ConnAck 훅 재구독·재announce) · ④ `at_pose`(월드 노드 좌표라야 첫 라우팅 성립).

### 실증 (verify-by-running, #164)

- **작업 할당 왕복**: 로봇 상시 기동 → fleet(임베디드 브로커, stub 0) → patrol 미션이 conduit 로봇에 할당 → 로봇이 MQTT 로 수신(`task/type=navigate/mission` = mission fidelity 전달) → accept ack + executing_task 보고. cmd/ack/state 3토픽 왕복, 에러 0.
- **Fleet 재시작 → 동일 결과**(Master 요구): 로봇 상시 기동·Fleet#1 작업 할당 → **Fleet 만 죽였다 재시작(로봇 유지)** → 로봇이 새 임베디드 브로커에 재연결 → idle 재announce → **Fleet#2 재-작업할당**(할당 2회 관측). 최소 로봇은 재연결 시 idle 로 재announce(새 Fleet 이 옛 태스크 모름) — **구동 로봇 mid-task 복구는 TASK-170**(Fleet 영속).
- 검증: conduit **7** tracer green · clippy/fmt 0 · fleet-serve+conduit-robot 빌드.

### 발견/규율

- **교착 = "들어본 로봇만 스케줄"**: fleet `available` 은 로봇의 **보고 스냅샷** 기반(`robot_states()`→`is_available()`). conduit 로봇이 작업 할당 전 무보고면 available=false → 영영 안 받음. 해소 = 로봇 초기 idle 보고 + retained.
- **Master 어휘 정정(#164)**: "배차" 쓰지 말 것 → **작업 할당**. 우리는 **로봇 관리**(이동+고정)이지 車 할당이 아니다(메모리 `avoid-baecha-use-task-assignment`). 코드/proto 의 영문 `dispatch` 식별자는 유지.
- **연결 구조 논의(Master)**: MQTT 가 중간에 있어 "fleet=클라이언트/로봇=서버"가 문자 그대로는 아니고, 브로커가 fleet 내장이라 fleet 가 떠야 로봇이 붙는다 — 큰 흐름은 fleet→로봇이라 지금 구조 유지(Master 확인). 핵심 = 로봇이 브로커에 **계속 연결 시도**.

## 잔여 / 다음

- ~~**슬라이스 B**~~ **Done (#164)** — 위 §슬라이스 B. 브로커 배치 = Fleet 내장(ADR-053) · conduit 로봇 실배선 · Fleet 재시작 동일 결과.
- **TASK-170 mid-task 영속 복구** — 구동 로봇이 `executing_task` 를 계속 들고 Fleet 이 영속에서 바인딩 재구성(현재 최소 로봇은 재연결 시 idle 재announce). ADR-051 D2.
- **Solution-주도 시나리오 경로** — order-sim 을 fallback 스케줄 대신 Solution 의 `SyncSimulation`
  (ADR-043)으로 구동 + `Running(Simulation)` 솔루션 승격·시딩(현재는 order-sim 직접 구동).
- **경화** — F1 포트 이전 결정 · F2 agent/signal mTLS · 브로커 인증/ACL(로봇별 토픽 격리, ADR-053 후속).
- **콘솔 합류** — vite dev(사설 CA 신뢰) 또는 정적 산출물로 브라우저까지 왕복(B10 배포 형상).
- **conduit-robot 오케스트레이션** — `run-local-stack.ps1` 에 conduit 모드 추가 또는 별도 스크립트(현재는 수동 env 기동, deploy/README 문서화 대상).
