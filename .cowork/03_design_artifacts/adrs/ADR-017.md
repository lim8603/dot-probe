# Architecture Decision Record (ADR)

---

## ADR ID
`ADR-017`

## 제목
Simulation Architecture — 2평면 분리 (로봇 제어 통일 vs 시뮬레이터 관리), 디바이스 계층 스왑, `SimulatorControlPort` (Solution↔Simulator)

## 상태
**다른 ADR 이 정정한 결정이 있다** — ADR-070(시뮬레이터를 켜는 길은 솔루션 시작 하나이고 솔루션이 시뮬레이터를 소유한다 · 가상 로봇 한 대 = 로봇 서버와 같은 조립). 이 문서의 `SimulatorControlPort` 는 세우지 않았다(TASK-129 Cancelled #438) — 두 평면을 가른다는 결정과 장치 계층 스왑은 그대로다.

Accepted (2026-06-15) — 메서드 레벨 설계는 TASK-129 에 위임

> **#215 포인터 (PROP-003 D5)** — 평면 ② 의 wire 초안 `proto/simulation.proto`(`SimulationService`)는 쓰이지 않아 걷었다. 오더 시뮬레이터는 `OrderSimSyncService.SyncSimulation`(ADR-043 · ADR-070)이 맡고, 주행 시뮬레이터 기동 요청은 ADR-070 단계 C(MS-006)에서 **`SimulatorSwitchService`**(`SwitchOn` · `SwitchOff` · `GetSwitch`)로 새로 만든다. 평면 분리 결정 자체는 그대로다.

> **#264 포인터 (ADR-070 Am.4)** — 평면 ① 「시뮬레이터의 로봇 = `core/probe-robot` + 가상 DevicePort」를 **로봇 서버와 같은 조립**(`RobotProcess` + 가상 장치 + 규약 실행기 주인 + 관제 링크 · 한 대를 조립하는 라이브러리 단위)으로 구체화했다. conduit 대역(`MqttConduitRobot` · `conduit-robot`)도 아래 `probe-adapter-sim` 과 같은 **계약 시험 더블** 지위다.

---

## ADR 필요성 판단

- [x] 제약: 시뮬레이터·실물 로봇의 통신 경계 구조를 장기 규정.
- [x] 확장성: 외부 통신 인터페이스(VDA5050/VDA5050EX/Custom)를 sim 으로 사전 검증 가능케 하는 토대.
- [x] 운영 영향: `probe-adapter-sim` 의 지위(stub) + `servers/simulation`(MS-006) 설계 방향 결정.
- [x] 두 축 이상이 얽혀 ADR 로 남길 가치가 있다.

---

## Context (맥락)

Probe 의 핵심 목적 중 하나는 **동일 계약으로 시뮬레이터와 실물 로봇을 제어**하는 것. 그런데 "그럼 Sim 인터페이스를 만드는 게 맞냐"는 질문이 **세 번 반복**되며 매번 암묵적으로 흩어졌다 (#060 이전 + #061). 근본 원인: 서로 다른 두 관심사를 "sim" 한 단어로 뭉뚱그린 것.

현 `plugins/adapters/probe-adapter-sim` (`SimAdapter` + 내부 `SimRobot`) 은 `FleetInterfacePort` 를 구현하면서 자체 로봇 거동(tick/battery/navigate)을 손으로 구현 — `core/probe-robot`(RobotRuntime) 과 **코드 0% 공유**하는 평행 구현이며, 시뮬레이터 관리 평면은 부재하다. 즉 ① 로봇 제어도 ② 시뮬레이터 관리도 아닌 잡종.

## Decision Drivers (결정 요인)

- "동일 계약" 목적: 로봇 제어 인터페이스는 sim/실물 **통일**되어야 sim 으로 실물용 인터페이스를 검증할 수 있다.
- Fleet 은 sim/실물을 **구분하지 않아야** 한다 (sim-agnostic).
- 반복되는 "Sim 인터페이스?" 혼란을 명문화로 종결.

## Options Considered (검토한 옵션)

### Option A: sim 을 별도의 *로봇 제어* 인터페이스로 (현 `probe-adapter-sim` 의 암묵 모델)
- 장점: 빠른 초기 테스트.
- 단점: 로봇 거동을 두 번 구현(divergence 리스크), "동일 계약" 목적 위배, ①/② 평면 혼동.

### Option B: 2평면 분리 (채택)
- 장점: 로봇 제어 통일 유지 + 시뮬레이터 관리를 별도 평면으로 분리. Fleet sim-agnostic. sim 이 실물용 통신 인터페이스를 재사용 → 사전 검증 가능.
- 단점: 시뮬레이터 관리 포트(`SimulatorControlPort`) 신설 필요.

## Decision (결정)

**Option B 채택 — 2평면 분리.**

### 평면 ① 로봇 제어 (통일)
- `FleetInterfacePort` (VDA5050 / VDA5050EX / Custom). **sim 로봇도 실물과 동일하게** 이 인터페이스로 Fleet 과 통신.
- 시뮬레이터의 로봇 = `core/probe-robot`(동일 도메인 코드) + **가상 DevicePort 구현**(`probe-device-virtual`, ADR-012 "행동, 물리 아님"). 바뀌는 것은 *디바이스 계층뿐* — 인터페이스가 아니다.

### 평면 ② 시뮬레이터 관리 (sim 전용, 신설)
- **`SimulatorControlPort`** — driver = **Solution 서버** (Solution↔Simulator).
- 책임: 솔루션 인스턴스화(로봇 roster·모델·**per-robot comm 인터페이스 선택**·world·fidelity), start/stop/reset, speed/scenario 제어, sim 준비상태(preparing→ready→running→stopped)·에러 보고.
- 근거: Solution 서버가 이미 "솔루션 라이프사이클(생성/시작/정지) + 기준정보 + World Pack" 의 권위자 (TASK-015/016/018). "sim 모드로 솔루션 인스턴스화" 는 그 자연 확장.
- **경계**: 로봇 주행 제어·텔레메트리는 ②에 흐르지 않는다 — 인스턴스화 후 **Fleet↔(sim)로봇이 ①로** 처리. Solution 은 *띄우고*, Fleet 은 *운전*한다.

### `probe-adapter-sim` 의 지위
- **테스트 stub 으로 재분류 (de-sim).** "시뮬레이터" 가 아니라 `FleetInterfacePort` 의 가볍고 의존성 없는 계약 테스트 더블. retire 가 아니라 **정체성 정정** — 빠른 contract 테스트용으로 당분간 유지.
- follow-up: sim 을 떼고 stub 임을 드러내는 이름으로 변경(`probe-fleet-interface-stub` 또는 `probe-tests` 픽스처화), 실제 거취는 `servers/simulation` 도입 시 재결정 (TASK-130).

## Consequences (결과)

### 긍정적
- 로봇 제어 통일 유지 → **새 통신 인터페이스(VDA5050EX/Custom)를 실물 배포 전 sim 으로 검증** 가능 (킬러 기능).
- Fleet sim-agnostic — 제어 루프가 단순해짐.
- 3회 반복된 "Sim 인터페이스?" 혼란 종결 (명문 기록).

### 부정적 / Trade-off
- `SimulatorControlPort` 신설 비용 (TASK-129).
- `probe-adapter-sim` 의 stub 정체성 정정 작업 (TASK-130).
- ② 메서드 레벨 계약 + Benchmark(개념 §6.1 Fleet 귀속)가 ②를 *소비*하는지 여부는 TASK-129 에서 확정.

## 관련 문서
| 항목 | 참조 |
|------|------|
| 관련 Intent | `INT-002` (시뮬레이션/Replay), `INT-003`, `INT-004` |
| 관련 Milestone | `MS-006` (Simulation & Replay), `MS-010`(probe-device-virtual), `MS-003`(Solution) |
| 관련 ADR | `ADR-016`(hexagon/구조 — D2 Robot↔Simulator 코드 공유), `ADR-012`(2-Layer Device, 행동-not-물리), `ADR-001`(FleetInterfacePort) |
| 관련 Task | `TASK-129` (SimulatorControlPort), `TASK-130` (probe-adapter-sim → stub), `TASK-052`(Three-Tier Sim), `TASK-087`(probe-device-virtual) |
