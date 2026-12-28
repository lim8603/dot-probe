# 시뮬레이션 시작 트리거 일원화 — 설계 노트

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-070. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> **유형**: 설계 논의 기록 (Design Discussion Record)
> **일자**: 2026-09-12 (#197)
> **참여**: Master(lim8603) + AI(Opus 5)
> **맥락**: B33 내용 확인 → 오더 · 로봇 시뮬레이션의 시작 트리거 실사 → 개념설계 대조 → Master 지시 「솔루션 시작으로 일원화하고 나머지 트리거는 거둬들인다」
> **상태**: 계획 초안 — Master 승인 대기

---

## 1. 문제

오더 시뮬레이션과 로봇 시뮬레이션의 **시작 트리거가 서로 다른 층에 흩어져 있고**, 그중 어느 것도 솔루션의 실행 모드(시뮬레이션 / 라이브)를 온전히 보지 않는다. 개념설계는 이 문제를 이미 풀어 두었는데(§8.2 Step 5 · §13.2.7 SOL-SLN-003), 구현이 그 경로로 오지 않았다.

### 1.1 실측 — 지금 트리거를 쥔 쪽 (#197)

| # | 트리거 | 쥔 쪽 | 근거 |
|---|---|---|---|
| T1 | order-sim **프로세스 기동** | 사람 또는 agent `CONTROL_START` | `proto/agent.proto:260` |
| T2 | order-sim **기동 = 즉시 발행** | 코드 고정 (`running: true`) | `servers/order-sim/src/bin/serve.rs:822` |
| T3 | order-sim **파일 스케줄 fallback** | `ORDER_SIM_SCHEDULE` 환경변수 | 같은 파일 `:673` |
| T4 | order-sim **붙을 Fleet** | `FLEET_GRPC_URL` 하나 (라이브 Fleet 도 받는다) | 같은 파일 `:795` |
| T5 | order-sim **실행 바** start · stop · reset | 클라 `OrderSimulationView` · 역할 Developer/Administrator | `servers/order-sim/src/http.rs:48` |
| T6 | **로봇 시뮬레이터 생성** | `FLEET_STUB_ROBOTS` **환경변수 · 기본값 2** | `servers/fleet/src/bin/serve.rs:438` |
| T7 | 솔루션 **시작** | 클라 → `POST /solutions/{id}/start` | `servers/solution/src/entities/solutions.rs:746` |

**T7 은 이미 개념설계대로 서 있다** — 상태 전이(`Running(Simulation)` / `Running(Live)`) + `commission_robots`(InitFleet) + 시뮬레이션일 때만 `sync_simulation`. 문제는 **T1~T6 이 T7 을 거치지 않고도 성립한다**는 점이다.

### 1.2 개념설계가 정의한 트리거

`imported_context/probe_concept_design.md` §13.2.7 **SOL-SLN-003 — 솔루션 시작 (시뮬레이션 모드 / Live 모드 선택)**, 우선순위 **상**:

| 모드 | 절차 |
|---|---|
| **시뮬레이션** | ① 관제 서버에 World Pack + 구성 전달 · **기동 요청** ② **주행 시뮬레이션 서버**에 가상 로봇 구성 · 파라미터 전달 · **기동 요청** ③ 관제가 그 가상 로봇 Adapter 와 **VDA5050 연결** ④ 상태 보고 |
| **Live** | ① 관제 서버에 World Pack + 구성 전달 · 기동 요청 ② 관제가 **실로봇 Adapter** 와 VDA5050 연결 ③ 상태 보고 |

**차단이 별도 장치가 아니다.** Live 절차에는 ②(시뮬레이터 기동 요청)가 아예 없으므로, 라이브에서 시뮬레이터가 뜰 자리가 구조적으로 없다. 이것이 B33 이 찾던 답이다.

### 1.3 절차 대조

| 개념설계 절차 | 현재 | 격차 |
|---|---|---|
| ① 관제 기동 요청 + World Pack | ✅ `commission_robots`(InitFleet) | 기동 요청이 아니라 로봇 인계 — 프로세스는 이미 떠 있다고 전제 |
| **② 주행 시뮬레이터 기동 요청** | ❌ **없음 — `FLEET_STUB_ROBOTS=2` 가 대신** | **핵심 격차** |
| ③ 가상 로봇 Adapter VDA5050 연결 | ❌ in-process 등록 | 연결 개념 자체가 없다 |
| ④ 상태 보고 | △ 솔루션 상태만 | 서버 연결 상태는 SOL-SLN-005 |
| (오더) 시나리오 전달 | ✅ `sync_simulation` · 라이브 제외 | T3·T4 우회로가 남아 있다 |

---

## 2. 왜 이렇게 됐나 — 계획 실태

**MS-006 「Simulation & Replay」가 `Planned` 이고 착수되지 않았다.** 산출물에 `servers/simulation` 이 명시되어 있다.

| 항목 | 상태 | 내용 |
|---|---|---|
| **MS-006** Simulation & Replay | **Planned** | `servers/simulation` · Event Log 3계층 · Replay. 의존 = MS-002 · MS-004 |
| TASK-052 Three-Tier 시뮬레이션 엔진 | Planned | Fidelity Low/Medium/High · Tier 1/2 구현 · Tier 3 슬롯 정의 |
| TASK-054 Run Reproduction | Planned | RunBundle 재실행 |
| TASK-163 가상 로봇 화면 | Planned (#141 신설) | 솔루션 배정 로봇의 속성 편집 |
| TASK-164 가상 환경 화면 | Planned (#141 신설) | 세계 결함 주입 (B21) |
| TASK-130 stub 정체성 정정 | **Done (#117)** — 거취 재결정만 잔존 | *"실제 거취(retire vs 유지)는 `servers/simulation`(TASK-052+) 도입 시 재결정"* |

**TASK-130 이 이미 이 상황을 예고했다.** `probe-fleet-interface-stub` 은 **테스트 stub** 으로 정체성이 정정된 크레이트인데, 지금 Fleet 의 프로덕션 바이너리가 그것을 기본 2대 띄우고 있다. 거취 재결정의 트리거(`servers/simulation` 도입)가 오지 않은 채 데모 형상이 굳었다.

**진행 순서 문제는 이미 리스크로 등재되어 있었다** — RSK-014 「Depth-first 진행 순서 리스크」. 트리거 3종은 모두 해소(Closed)되었으나, 이번 건은 그 세 트리거에 없던 네 번째 발현이다: **MS-007(클라이언트) 작업 중에 MS-006 의 부재가 화면 계약으로 드러났다.**

---

## 3. 시안 요청이 이것을 짚었다 — 처리 경위

Master 3차 시안 요청(`master_design_request_3rd_2026-09-12.md`) **11.6**:

> 솔루션 추가 시, **시뮬레이션 주문 SW, 시뮬레이션 로봇 SW 연동을 표현**하여, live 와 simulation 을 구분하는 것에 대한 검토.

#195 에서 이 항목은 **D10** 으로 결정되었다(`design/design-context.md:246`):

> **D10 — 시뮬 · 라이브 구분은 추가 다이얼로그가 아니라 배정 축**(`SolutionAssign` 세그먼트). 추가 시 기본 = 시뮬레이션 · 시뮬 오더 SW · 로봇 SW 연결은 배정 탭

그리고 TASK-180 **S13**(`Planned`)으로 잡혀 있다 — `environment_profile` 클라 전송 + 배정 탭 세그먼트 + **`sim_order_sw` · `sim_robot_sw` 소프트웨어 인스턴스 FK 둘**.

### 3.1 무엇이 어긋났나

항목이 누락된 것은 아니다. **원 취지가 화면 배치 문제로 좁혀 읽혔다.**

| | Master 요청 | D10 이 읽은 것 |
|---|---|---|
| 무엇 | 솔루션이 **어느 시뮬레이터를 쓰는지 소유**해서 live/simulation 을 가른다 | 시뮬/라이브 **표시를 어느 화면에 둘 것인가** |
| 어디 | 솔루션 **추가 시** | 추가 다이얼로그는 그대로 · 배정 탭으로 이동 |
| 결과 | 기동 소유권이 솔루션에 선다 | FK 두 칸이 배정 탭에 생긴다 |

D10 권고를 낸 것은 AI 이고 Master 는 「권고대로」로 승인했다. **권고가 개념설계 SOL-SLN-003 을 대조하지 않은 것이 실책이다** — 대조했다면 「연동 표현」이 화면 칸이 아니라 **기동 요청의 대상**임이 그 자리에서 드러났을 것이고, `FLEET_STUB_ROBOTS` 도 그때 보였을 것이다.

---

## 4. 목표 구조

```mermaid
flowchart TB
    subgraph client["솔루션 통합 클라이언트"]
        start["솔루션 시작<br/>(실행 모드 선택)"]
    end

    subgraph sol["솔루션 관리 서버"]
        gate{"environment_profile"}
    end

    subgraph simpath["시뮬레이션 경로"]
        ordersim["오더 시뮬레이터<br/>기동 + 시나리오"]
        robotsim["주행 시뮬레이션 서버<br/>가상 로봇 N대"]
    end

    subgraph livepath["라이브 경로"]
        real["실로봇 Adapter<br/>(conduit · VDA5050)"]
    end

    fleet["관제 서버<br/>World Pack + 구성"]

    start --> gate
    gate -->|SIMULATION| ordersim
    gate -->|SIMULATION| robotsim
    gate -->|SIMULATION / LIVE| fleet
    gate -->|LIVE| real
    robotsim -.VDA5050.-> fleet
    real -.VDA5050.-> fleet
    ordersim -.오더.-> fleet
```

**불변식**: 시뮬레이터를 켜는 경로는 `gate` 를 지나는 것 하나뿐이다. 라이브 분기에는 시뮬레이터로 가는 화살표가 없다.

---

## 4.1 왜 「서버 하나가 N대를 든다」여야 하나 — 주소 논거 (Master #197)

Master 지적: *"시뮬레이터 PC 는 하나이고 IP 는 같고 포트만 바꿔서 연결해야 되는 상황. 실제 로봇이라면 IP 가 전부 다름. 이걸 시뮬레이터에 연결시키려면 방법은 컨셉에서 정한 방법밖에."*

실사로 갈라 보면 축이 둘이고, **둘 중 하나에서 정확히 이 문제가 난다.**

| 축 | 연결 방향 | 식별자 | 주소 문제 |
|---|---|---|---|
| **관제 ↔ 로봇** (conduit MQTT · ADR-053) | **로봇 → 브로커** | `CONDUIT_ROBOT_ID=<uuid>` | **없다.** 관제는 로봇 IP 를 모르고, 한 PC 에서 N개가 붙어도 UUID 로 갈린다 |
| **클라이언트 → 주행 뷰** (개념설계 §8.2 Step 7) | 클라이언트 → 로봇/시뮬 | **주소** | **있다.** 실로봇 = 로봇마다 IP · 시뮬 = PC 하나이므로 포트로 갈라야 한다 |
| **agent 원격 관리** (ADR-048) | agent = 호스트마다 하나 | 호스트 | **있다.** 프로세스를 N개 띄우면 SW 인스턴스 원장도 N행이 되고 agent 가 N개를 감독한다 |

**개념설계의 답이 두 문제를 동시에 없앤다.** 주행 시뮬레이션 서버는 **프로세스 하나가 가상 로봇 N대를 드는** 형상이므로(§13.6 SIM-002 「다수 가상 로봇 동시 실행(N개)」):

- 주행 뷰가 붙을 주소가 **하나**다 — 포트를 로봇 수만큼 벌릴 필요가 없다.
- SW 인스턴스 원장에 **한 행**으로 선다 — 그래서 단계 A 의 `sim_robot_sw_id` 가 **FK 하나**인 것이 맞다.
- 실로봇 전환 시 바뀌는 것은 Adapter 뿐이고 관제·Plugin 은 동일 코드(§8.2 Step 9).

**반대로 「가상 로봇 = 프로세스 N개」로 가면** 포트 N개 · SW 인스턴스 N행 · agent 감독 N개가 되고, 실로봇(로봇마다 호스트 하나)과 형상이 어긋난다. 지금 `conduit-robot` 바이너리가 그 모양이라 **TASK-067 의 실3프로세스 검증 형상을 그대로 늘리면 안 된다** — 그것은 계약 검증용이지 시뮬레이션 운영 형상이 아니다.

> 결론: 단계 C 의 `servers/simulation` 은 **N대를 드는 서버 하나**여야 한다. 이것은 선택이 아니라 주소·원장·감독 세 층이 함께 요구하는 형상이다.

---

## 5. 계획 — 3단

MS-006 본체(`servers/simulation`)는 큰 작업이고 지금 회차에 들어갈 수 없다. 그러므로 **지금 세울 수 있는 것**과 **MS-006 에 맡길 것**을 가른다.

### 단계 A — 소유권을 계약에 세운다 (지금 · TASK-180 S13 재정의)

Master 요청 11.6 을 **원 취지대로** 구현한다. 솔루션이 시뮬레이터 둘을 소유한다.

| 항목 | 내용 |
|---|---|
| 서버 | `solutions.sim_order_sw_id` · `sim_robot_sw_id`(소프트웨어 인스턴스 FK · nullable) · `environment_profile` 클라 전송 |
| 규칙 | `environment_profile = SIMULATION` 일 때만 둘을 채울 수 있다 · LIVE 이면 **비어 있어야 한다**(서버가 409) |
| 시작 검사 | `start` 가 시뮬레이션 모드인데 둘 중 하나라도 비면 **거절**(개념설계 §8.2 Step 5 괄호: *"시뮬레이션 모드를 위해 주행 시뮬레이션 SW 가 솔루션에 등록되어 있어야 한다"*) |
| 화면 | **추가 다이얼로그에 실행 모드 + 시뮬레이터 둘** — D10 을 뒤집는다. 배정 탭은 읽기로 비춘다 |

**D10 재검토가 필요하다.** 디자인 회신(`SolutionAssign` 세그먼트)은 살아 있으나 추가 다이얼로그 쪽이 새 요청이 된다.

### 단계 B — 트리거를 거둬들인다 (지금 · 신규 TASK)

| 트리거 | 처리 | 비고 |
|---|---|---|
| T2 order-sim `running: true` 부팅 | **`false` 로 뒤집는다** — 솔루션 시작이 켠다 | 주석의 「idle 로 뜨면 기동 실패와 구분이 안 된다」는 `/state` 의 `config_source` 로 이미 답이 있다 |
| T3 `ORDER_SIM_SCHEDULE` 파일 fallback | **은퇴** 또는 개발 전용 피처로 격리 | 개념설계 §6.4 는 「MVP 는 설정 파일 기반」이라 했으나 솔루션 경로가 선 지금 우회로다 |
| T4 `FLEET_GRPC_URL` 자유 연결 | 유지하되 **결속 검사** — 솔루션에 붙지 않은 상태로는 발행하지 않는다 | ADR-043 의 `solution_id` 결속을 발행 게이트로 승격 |
| T5 실행 바 start/stop/reset | **유지** — 개념설계 §9.4 의 pause/resume/step/rate 에 해당 | 「시작」이 아니라 「돌고 있는 것의 제어」로 뜻을 좁힌다 |
| T6 `FLEET_STUB_ROBOTS` 기본 2 | **기본값 0 으로 뒤집고**, 가상 로봇은 InitFleet 인계로 선다 | 단계 C 까지의 교량. 환경변수는 개발용으로만 남긴다 |
| T1 프로세스 기동 | 유지 — agent 가 무는 자리 | 프로세스 기동 ≠ 시뮬레이션 시작으로 분리되면 안전해진다 |

**핵심 뒤집기 둘**: `running: true → false`(T2)와 `FLEET_STUB_ROBOTS 2 → 0`(T6). 이 둘만으로 *"떠 있으면 돈다"* 가 *"솔루션이 켜야 돈다"* 로 바뀐다.

### 단계 C — MS-006 본체 (후속)

| 항목 | 내용 |
|---|---|
| `servers/simulation` | 개념설계 §13.6 SIM-001~009 — 가상 로봇 인스턴스 · N대 · 결정론 · Fidelity · **VDA5050(MQTT) 연결** · 상태 보고 |
| 솔루션 → 시뮬레이터 기동 요청 | SOL-SLN-003 절차 ② 의 실물 |
| `probe-fleet-interface-stub` 거취 | TASK-130 이 예고한 재결정 지점 — 테스트 stub 으로 되돌린다 |
| TASK-052 · 054 · 163 · 164 | 이미 등재된 계획 |

---

## 6. 결정 — Master 승인 (#197, 「권고대로 진행하자」)

| # | 항목 | 결정 |
|---|---|---|
| **Q1** | D10 을 뒤집는가 | ✅ **뒤집는다** — 추가 다이얼로그에 실행 모드 + 시뮬레이터 둘(원 요청 11.6 대로). 배정 탭은 읽기로 비춘다 |
| **Q2** | 단계 B 를 어느 TASK 로 | ✅ **신규 TASK 신설** = **TASK-181**(시작 트리거 일원화). B33 이 「착수 시 ADR 후보」라 적은 자리 → **ADR-070** |
| **Q3** | `ORDER_SIM_SCHEDULE` | ✅ **`dev` 피처로 격리**(은퇴는 개발 편의를 지운다) |
| **Q4** | 단계 B 착수 시점 | ✅ **지금** — 단계 A 와 한 벌. 소유권만 세우고 트리거를 안 거두면 계약이 거짓말을 한다 |

### 6.1 산출물 배치

| 산출물 | 내용 |
|---|---|
| **ADR-070** | 시뮬레이터의 시작 트리거는 솔루션 시작 하나다 (B33 의 ADR) |
| **TASK-181** | 단계 B — 트리거 일원화(서버 축) |
| **TASK-180 S13 재정의** | 단계 A — 소유권 계약 + 추가 다이얼로그(D10 뒤집기) |
| **design-context 새 요청** | D10 뒤집기 = 추가 다이얼로그에 실행 모드 + 시뮬레이터 둘 |
| **MS-006** | 단계 C — 이미 등재됨(TASK-052 · 054 · 130 거취 · 163 · 164) |

---

## 7. 관련

- 개념설계 `imported_context/probe_concept_design.md` §5.7 · §8.2 Step 5·9 · §9.4 · §13.2.7 SOL-SLN-003·005·007 · §13.6 SIM-001~009 · §99.32 Environment Profile
- `imported_context/probe_simulation_scope_discussion.md` — Tier 1/2/3 · Fidelity 매핑
- 이월 **B33**(시뮬/라이브 양립 불가) · **B21**(거부를 원인으로) · **B11**(관제 수동 발행) · **B27**(`OrderSource` 사람 계층)
- ADR-043(`SyncSimulation` · 솔루션 결속) · ADR-038(InitFleet 커미셔닝)
- MS-006 · TASK-052 · TASK-054 · TASK-130 · TASK-163 · TASK-164 · TASK-180 S13
- RSK-014 Depth-first 진행 순서 리스크
