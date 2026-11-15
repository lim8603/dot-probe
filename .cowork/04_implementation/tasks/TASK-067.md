# TASK-067 — 실3프로세스 실기동 / 오케스트레이션

| 항목 | 값 |
|---|---|
| 상태 | **Done (#174)** — 실작업 전부 종결(경화 F1/F2·conduit 오케스트레이션·SyncSimulation·mTLS conduit·브로커 ACL 결정된 보류 RSK-015·콘솔 배포 형상 ADR-059 결정+구현). 남은 건 별도 Task(TASK-170)·배포 형상 트리거별 후속. 〔이력〕 **슬라이스 A + B + C Done** — A(#164): Fleet+Solution+order-sim 3 실 프로세스 mTLS+실DB 주문 왕복(`run-local-stack.ps1`). B(#164): conduit `MqttConduitAdapter` 를 fleet-serve 에 배선(임베디드 rumqttd 브로커) + `conduit-robot` 실 프로세스 **작업 할당 왕복** + **Fleet 재시작 → 동일 결과**. **C(#168): 콘솔 합류 + 실 알람 end-to-end** — `MqttConduitRobot::with_alarms` 신설, 실 conduit 로봇의 래치 E-stop 이 실 Fleet WS 로 **콘솔 알람 탭 「활성」에 관통**(목킹 아님, B20 실데이터 게이트 해소). 잔여 = run-local-stack conduit 모드 · Solution-주도 SyncSimulation · mTLS conduit · 경화(A F1/F2) |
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
| Solution | `solution-serve` | default (no `insecure-plaintext`) | HTTP `8080` · agent `27420` · fleet-signal `27421` | `DATABASE_URL` · `OTA_PUBLIC_KEY`(64hex Ed25519) · `JWT_SECRET`(≥32B) · `PROBE_TLS_CERT/KEY` |
| Fleet | `fleet-serve` | `--features serve` | gRPC `21061` · WS `8081` | `JWT_SECRET` · `WORLD_IR_PATH` · `PROBE_TLS_CERT/KEY` · `PROBE_TLS_CLIENT_CA`(→mTLS) · `REDIS_URL`(opt) |
| order-sim | `order-sim-serve` | `--features serve` | HTTP `21071` · gRPC `21081` · peer `21091` | `JWT_SECRET` · `FLEET_GRPC_URL`(https) · `PROBE_TLS_CERT/KEY` · `PROBE_TLS_CA` · `PROBE_TLS_CLIENT_CERT/KEY` · `ORDER_SIM_SCHEDULE`(fallback drive) |

> 포트는 **ADR-057(#173)** 로 전 OS 동적 범위(≥32768) 밖으로 내렸다 — 위 표는 그 새 기본값이다(옛값 51061·51071/81/91·47420/47421).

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

- **F1 — Windows ephemeral 포트 충돌** — **종결 (#173, ADR-057).** order-sim 기본 포트 `51071/51081/51091`
  와 Fleet `51061` 이 Windows 동적/ephemeral 범위(49152–65535) 안이라, 아웃바운드가 그 포트를 source 로
  훔치면 bind 가 `WSAEADDRINUSE(10048)` 로 실패한다(#164 51071 실발생). **#173 이 두 번째 갈래를 실측**:
  WinNAT/Hyper-V 동적 예약(`netsh ... excludedportrange` = 50997–51096)이 51061 을 덮어 fleet-serve 가
  gRPC bind 에서 **`WSAEACCES(10013)`** 로 기동 즉시 크래시. **Master 결정 = 전역 이전 착수(+"Linux 도 포함").**
  동적 범위 하한이 OS 마다 달라(Windows/macOS 49152·**Linux 32768**) 세 OS 다 벗어나려면 32768 밑 — 처음 41xxx
  로 잡았다가 **21xxx/27xxx** 로 재하향. 새 기본값 = Fleet gRPC **21061** · order-sim **21071/21081/21091** ·
  Solution agent **27420**·fleet-signal **27421** · agent discovery **27411**·control **27412**(바이너리 상수 자체 ·
  env 오버라이드 아님). WS 8081·Solution HTTP 8080 은 이미 범위 밖. 실 스택 4건 verify-by-running 관통(conduit
  디스패치·conduit 알람·기본 주문 왕복 MissionCompleted·세 모드 모두 크래시 소멸). 상세 = [ADR-057](../../03_design_artifacts/adrs/ADR-057_Service_Ports_Below_Ephemeral_Range.md).
- **F2 — agent/fleet-signal 표면 mTLS 강제** — **Done (#173).** 실사가 함정을 드러냈다: Solution 의 세 표면
  (HTTP API 8080·agent 27420·fleet-signal 27421)이 **같은 전역 `server_transport()`=`PROBE_TLS_CLIENT_CA`** 를
  읽어, 전역으로 켜면 **브라우저 bearer API(8080)까지 mTLS** 가 되어 콘솔이 깨진다. **Master 결정 = 전용 env
  신설**: `probe_tls::ENV_AGENT_CLIENT_CA`(`PROBE_TLS_AGENT_CLIENT_CA`) + `server_transport_with_client_ca(env)`
  변형(서버 cert/key 는 공용, client-CA 만 표면별). agent·fleet-signal 이 그 변형을 써 전용 CA 로 클라 인증서를
  강제하고, HTTP API 는 전역 env(미설정)라 bearer 유지. `run-local-stack` 이 mTLS 모드에서 자동 주입. **verify-by-running**:
  기동 배너 = agent/signal `mutual=true`(client_ca_env=AGENT)·HTTP API `mutual=false`(CLIENT_CA). 런타임(openssl):
  27420 에 **인증서 없이 = `tlsv13 alert certificate required` 거절** · 인증서 제시 = 핸드셰이크 성공 · 8080 certless 수용.
  probe-tls 테스트 통과·clippy/fmt 0. 상세 = [ADR-041](../../03_design_artifacts/adrs/ADR-041_Transport_Security_And_Service_Identity.md).

## 슬라이스 B — conduit MQTT 로봇 실배선 + 브로커 배치 (Master 결정, #164)

Master 결정(AskUserQuestion): 브로커 배치 = **Fleet 내장(rumqttd)** ([ADR-053](../../03_design_artifacts/adrs/ADR-053_Conduit_MQTT_Broker_Placement.md)). 착수 실사: fleet-serve 는 인프로세스 `StubAdapter` 만 물고, conduit 어댑터는 크레이트 tracer 에만 있었다(어느 서버도 안 문다).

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

## 슬라이스 C — 콘솔 합류 + 실 알람 end-to-end (#168)

B20(로봇 알람 축, ADR-054)이 백엔드·프론트까지 섰으나 **실 활성 알람 데이터로 콘솔을 구동한 적이
없었다**(프론트 검증은 목킹 WS). 이 슬라이스가 그 게이트를 실 스택으로 닫는다 — 브라우저를 루프에 넣는다.

### 코드 (유일 신설)

conduit-robot 이 쓰는 `MqttConduitRobot` 에 **알람 보고 경로가 없었다**(gRPC 루프백 `ConduitRobotServer`
에만 `report_alarms`). 추가:
- `MqttConduitRobot::with_alarms(Vec<pb::Alarm>)` — 상태 리포트(리테인 초기 idle + 재연결 재announce +
  실행 리포트)에 상시 알람을 실어, Fleet `AlarmManager` 가 raise 하고 빈 집합 보고 전까지 서 있게.
- `robot_state()` 추출(idle/executing 리포트 dedupe · `serve_inner` 줄 상한 유지).
- `conduit-robot`: `CONDUIT_ROBOT_ALARM="code|grade|message|recovery"` 로 래치 알람 · `start_pose_from_env`/`alarm_from_env` 분리.
- tracer `standing_alarm_round_trips_over_mqtt`(등급·복구성격 MQTT 왕복 생존). conduit **8** · clippy/fmt 0.

### 실증 (verify-by-running, 실 스택 · 목킹 아님)

Postgres + `solution-serve-test`(:8080) 재활용 → **`fleet-serve`(serve,insecure-plaintext, 임베디드 브로커
:1883, `FLEET_STUB_ROBOTS=0`, `CONDUIT_MQTT_ROBOTS=<uuid>`)** + **`conduit-robot`**(래치 Emergency E-stop,
`CONDUIT_ROBOT_ALARM`) + **vite dev + 실 브라우저 로그인(admin/admin)**. Solution 발급 JWT 를 Fleet 이 **같은
`JWT_SECRET`** 로 검증(WS subprotocol `bearer.<jwt>`). 흐름:
`conduit-robot(실 프로세스) → MQTT 브로커(fleet 내장) → MqttConduitAdapter → RobotStateUpdated.alarms →
AlarmManager reconcile → FleetUpdate.alarms → Fleet WS → 콘솔 알람 탭 「활성」`. 화면 = `비상 · CONDUIT-01 ·
현장 Reset 필요 · 0:00 · Emergency stop latched`. (클리어 경로는 conduit tracer + #167 `conduit_alarms` 가 커버.)

### 잔여

- ~~**run-local-stack.ps1 conduit+알람 모드**~~ **Done (#173)** — `-Conduit`(order-sim 대신 임베디드 브로커+
  `conduit-robot`·stub 0·DEMO_PATROL 구동·plaintext 함의) + `-Alarm`(래치 E-stop 상시 알람). 실 스택
  verify-by-running: `-Conduit` = navigate 디스패치 MQTT 왕복 · `-Alarm` = E-stop 알람이 Fleet `alarms[]`
  까지(origin Robot·E-stop 로봇은 배정 제외라 디스패치 없음 = 정상). README·주석 동반. **이 슬라이스가 F1 을
  드러내 ADR-057 전역 포트 이전을 낳았다**(위 §발견 F1).
- ~~**mTLS 로 conduit 로봇**~~ **Done (#173)** — conduit 크레이트는 `connect_mtls`/`serve_mtls` + tracer(성공·익명거부, #163)를 이미 가졌고, gap 은 **실 경로 배선**이었다. fleet 임베디드 브로커가 `PROBE_TLS_*` 있으면 `rumqttd::TlsConfig::Rustls`(capath=client CA=클라 인증서 요구)로 뜨고 · `wire_conduit_robots` 가 fleet 자체 어댑터를 `connect_mtls`(client_material) 로 · `conduit-robot` bin 이 `serve_mtls`(probe-tls 정규 dep 추가, 라이브러리는 여전히 rustls 타입만) · `run-local-stack -Conduit` 가 **mTLS 기본**(`-Plaintext` 는 cert-free). **verify-by-running 양쪽**: `-Conduit` = 브로커 `[mTLS]`·robot "mTLS to broker"·디스패치 관통(fleet.err 0) · `-Conduit -Plaintext` = 평문·디스패치 관통. 상세 = [ADR-053](../../03_design_artifacts/adrs/ADR-053_Conduit_MQTT_Broker_Placement.md).
- **콘솔 정적 산출물/사설 CA 신뢰**(지금은 vite dev).

## 잔여 / 다음

- ~~**슬라이스 B**~~ **Done (#164)** — 위 §슬라이스 B. 브로커 배치 = Fleet 내장(ADR-053) · conduit 로봇 실배선 · Fleet 재시작 동일 결과.
- ~~**콘솔 합류 + 실 알람**~~ **Done (#168)** — 위 §슬라이스 C. 실 conduit 로봇 알람이 실 Fleet WS 로 콘솔 「활성」에 관통(목킹 아님). 잔여 = run-local-stack conduit 모드·mTLS conduit·콘솔 배포 형상.
- **TASK-170 mid-task 영속 복구** — 구동 로봇이 `executing_task` 를 계속 들고 Fleet 이 영속에서 바인딩 재구성(현재 최소 로봇은 재연결 시 idle 재announce). ADR-051 D2.
- ~~**Solution-주도 시나리오 경로**~~ **Done (#173)** — order-sim 을 fallback 스케줄 대신 Solution 의
  `SyncSimulation`(ADR-043)으로 구동. 배선은 전부 존재했고(3 트리거·`ORDER_SIM_GRPC_URL`·0028·수신부, TASK-158)
  gap 은 **실 스택 검증뿐**(E2E 가 order-sim 목킹). `run-local-stack.ps1` non-conduit Solution env 에
  `ORDER_SIM_GRPC_URL`(21081)+클라 mTLS 배선(`-Sync` 무대) + **E2E `client/e2e/simulation-sync.spec.ts`**
  (목킹 제거·`Running(Simulation)` 솔루션에 예약 생성→실 push→order-sim `/state`=sync 관통, `E2E_ORDER_SIM_LIVE=1`
  게이트). **verify-by-running**: 실 스택에서 예약 생성 2초 만에 order-sim `config_source` file→sync·solution_id
  일치·시드 예약 적재 = **실 스택 최초 push 실증**. Master 스티어 = 최종 E2E. 상세 = [deploy/README](../../../deploy/README.md#solution-driven-scenario-syncsimulation-task-067-adr-043).
- **경화** — ~~F1 포트 이전~~ **Done (#173, ADR-057)** · ~~F2 agent/signal mTLS~~ **Done (#173)** ·
  ~~브로커 인증/ACL(로봇별 토픽 격리)~~ **결정된 보류 (#174, Master 확인)** — 내장 rumqttd 0.20 실사 결과
  접속 인증만 있고 **토픽 레벨 ACL·인증서 CN 결속 훅이 없다.** MVP·현 프로덕션 보안 = **mTLS 접속 + 관제별
  브로커 스코프**(inter-fleet 격리는 브로커 인스턴스 경계로 구조에서 확보 — ADR-053 근거 보강). intra-fleet
  로봇 대 로봇 격리는 **RSK-015 로 수용**하고, 필요해질 때 경로 = ADR-058 로봇별 신원 + 내장 rumqttd 인가
  훅(외부 브로커 교체 아님). VDA5050 도 인가를 브로커에 위임하므로 동일 벽.
- **콘솔 합류(배포 형상)** — **결정 완료 (#174, ADR-059, Master "제안대로 하자").** 콘솔 = 정적 산출물
  (`client/dist`)을 **Solution 서버가 tower-http `ServeDir`+SPA 폴백으로 직접 서빙**(무게이트웨이·직결 정합,
  `/api` 동오리진). Fleet WS·order-sim 은 직결(CORS) 유지. 리버스 프록시/게이트웨이 없음. 인증서 = 운영자 PC 가
  사설 CA 신뢰(ADR-058 궤도). 배포 형상 나머지(패키징·자산 B10/B39·네이티브 B8·토폴로지 ADR-022/015)는 트리거별
  후속. **구현 Done (#174)**: solution `serve.rs` `mount_console` — `PROBE_CONSOLE_DIR` 설정 시 tower-http
  `ServeDir`+`ServeFile`(index) 폴백을 라우터 `fallback_service` 로(미설정=API only·dev vite, 미존재 index=경고
  후 off). `build_router` 무변경(테스트 무영향)·bin 에서만 얹음. **verify-by-running**: 실 dist+실 서버 → `/`·미지
  SPA 경로 `/dashboard` = index.html(200 html, title Probe Fleet Console) · `/assets/*.js` = 정적(200 js 22KB) ·
  `/health` = json(라우트 우선) · `/api/v1/auth/me` 무인증 = **401 json**(SPA 비잠식) · 미지 에셋 = SPA 폴백.
  clippy/check 0. ⚠ 배포 형상 나머지(패키징·자산 B10/B39·네이티브 B8·토폴로지)는 트리거별.
- **conduit-robot 오케스트레이션** — `run-local-stack.ps1` 에 conduit 모드 추가 또는 별도 스크립트(현재는 수동 env 기동, deploy/README 문서화 대상).
