# TASK-067 — 실3프로세스 실기동 / 오케스트레이션

| 항목 | 값 |
|---|---|
| 상태 | **슬라이스 A Done (#164)** — Fleet + Solution + order-sim 3개 실 OS 프로세스가 **mTLS + 실 DB** 로 공존하고, 주문이 order-sim → (mTLS gRPC) → Fleet admit → 미션 → 스텁 로봇 → **OrderCompleted** 로 왕복. 반복 가능한 오케스트레이션 = `deploy/run-local-stack.ps1`. 잔여 = 슬라이스 B(conduit MQTT 로봇 실배선 + 브로커 배치 결정) · Solution-주도 시나리오 경로(SyncSimulation) · 경화 2건(아래 §발견) |
| 담당 | Forge |
| Milestone | MS-005 + MS-008 |
| Intent | INT-002 · INT-006 · INT-007 |
| 선행 | 전송 B 확정(ADR-052 §D6) · conduit Phase 2 코어(#163, TASK-171) · TLS/mTLS(ADR-041) · OTA 서명(TASK-149) |
| ADR | 없음 (슬라이스 A 는 오케스트레이션 — 새 결정 없음. 브로커 배치는 슬라이스 B 에서 ADR 후보) |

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

## 잔여 / 다음

- **슬라이스 B** — conduit `MqttConduitAdapter` 를 `fleet-serve` 에 config 로 배선(현재 인프로세스
  `StubAdapter` 만 문다) + 실 아웃오브프로세스 로봇 MQTT 연결 + **브로커 배치 결정**(rumqttd 내장 vs
  별도 프로세스 vs 외부 재사용, §D6 — ADR 후보). 코드는 `broker_host:port` 만 바꾸면 되고 불변 =
  연결 방향 역전(로봇·Fleet 이 나가서 브로커에 붙음).
- **Solution-주도 시나리오 경로** — order-sim 을 fallback 스케줄 대신 Solution 의 `SyncSimulation`
  (ADR-043)으로 구동 + `Running(Simulation)` 솔루션 승격·시딩(현재는 order-sim 직접 구동).
- **경화** — F1 포트 이전 결정 · F2 agent/signal mTLS.
- **콘솔 합류** — vite dev(사설 CA 신뢰) 또는 정적 산출물로 브라우저까지 왕복(B10 배포 형상).
