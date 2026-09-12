# TASK-181 — 시뮬레이터 시작 트리거 일원화 (ADR-070 구현)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#197)** — S1 · S2 · S4 Done(서버 축). 남은 것 = S3 `dev` 격리 · S5 실행 바 뜻 · S6 실기동 |
| 담당 | Forge |
| Milestone | MS-008 (Agent · OTA · Host Sim) · MS-005 |
| Intent | INT-003 · INT-007 |
| 선행 | **ADR-070**(#197) · ADR-043(`SyncSimulation` 결속) · ADR-038(InitFleet) · TASK-180 S13(소유권 계약) |
| 유래 | Master #197 — B33 실사에서 트리거가 일곱 갈래로 흩어진 것이 드러남. 「솔루션 시작으로 일원화하고 나머지 트리거는 다 거둬들인다」 |

---

## 목표

**시뮬레이터를 켜는 경로를 솔루션 시작 하나로 만든다.** ADR-070 결정 3·4·5 의 구현이다.
소유권 계약(결정 2)은 TASK-180 S13 이 들고, 이 TASK 는 **트리거를 거두는 쪽**을 든다.

핵심 뒤집기 둘 — `running: true → false` · `FLEET_STUB_ROBOTS 2 → 0`. 이 둘만으로
*"떠 있으면 돈다"* 가 *"솔루션이 켜야 돈다"* 로 바뀐다.

> ⚠ **범위 경계**: 이것은 트리거 일원화이지 **라이브 발행 차단이 아니다**. B33 의 나머지 반쪽(라이브에서
> 시뮬레이션을 못 쓰게 하는 것)은 **대체 경로가 먼저** — B11 관제 수동 발행 · B27 `OrderSource` 사람
> 계층이 서기 전에는 조이지 않는다(B33 원문 트리거).

## 실사 — 거둘 트리거 (#197)

| # | 트리거 | 근거 | 처리 |
|---|---|---|---|
| T1 | order-sim 프로세스 기동 | `proto/agent.proto:260` `CONTROL_START` | **유지** — 기동 ≠ 시작으로 분리되면 안전 |
| T2 | order-sim `running: true` 부팅 | `servers/order-sim/src/bin/serve.rs:822` | **`false` 로 뒤집는다** |
| T3 | `ORDER_SIM_SCHEDULE` 파일 fallback | 같은 파일 `:673` | **`dev` 피처로 격리** |
| T4 | `FLEET_GRPC_URL` 자유 연결 | 같은 파일 `:795` | 유지 + **결속을 발행 게이트로** |
| T5 | 실행 바 start · stop · reset | `servers/order-sim/src/http.rs` | **유지 · 뜻을 좁힌다**(제어이지 시작이 아니다) |
| T6 | `FLEET_STUB_ROBOTS` 기본 2 | `servers/fleet/src/bin/serve.rs:438` | **기본 0** + 개발 전용 |
| T7 | 솔루션 `start` | `servers/solution/src/entities/solutions.rs:746` | **유일한 트리거로 승격** |

## 슬라이스

| # | 내용 | 선행 | 상태 |
|---|---|---|---|
| **S1** | **order-sim 부팅 = 대기** — `running: false` 로 뒤집고, 「기동 실패와 구분이 안 된다」를 `/state` 로 답한다(`config_source` + 결속 + `running` 셋이 이미 상태를 말한다) | 없음 | **Done (#197)** — `running: matches!(config_source, ConfigSource::File)`. **예외 하나를 남겼다**: `ORDER_SIM_SCHEDULE` 로 규칙을 **명시적으로 준** 실행은 개발 경로이고 거기서는 기동이 곧 시작이다(그 파일을 준 사람이 이미 「돌려라」를 말했다). 그래서 `deploy/run-local-stack.ps1` 은 손대지 않아도 그대로 돈다 |
| **S2** | **결속이 발행 게이트다** — `solution_id` 가 없거나 그 솔루션이 `Running(Simulation)` 이 아니면 발행하지 않는다 | S1 | **Done (#197)** — **새 계약 없이 성립했다.** `apply_sync` 끝에서 `self.running = count > 0`. 스냅샷이 왔다는 것은 그 솔루션이 `Running(Simulation)` 이라는 뜻이고(`sync_simulation` 의 SQL 필터가 라이브를 이미 거른다 — ADR-043), 시나리오를 거둬 가면 멎는다. 별도 「발행 개시」 RPC 를 두려던 첫 계획보다 작다 |
| **S3** | **`ORDER_SIM_SCHEDULE` 격리** — `dev` 피처 뒤로. 기본 빌드에서는 `ConfigSource::None` 하나만 남는다. `deploy/` 스크립트·문서 동반 정정 | S1 | Planned — ⚠ S1 이 이 경로를 **부팅 자동 시작의 유일한 근거**로 삼았으므로, 격리하면 그 근거도 함께 `dev` 뒤로 간다(기본 빌드 = 늘 대기) |
| **S4** | **`FLEET_STUB_ROBOTS` 기본 0** — 뒤집고 개발 전용임을 주석·문서에 박는다 | 없음 | **Done (#197)** — 기본 `2 → 0`. **실사: 이 변수를 읽는 코드는 한 곳뿐이고**(`servers/fleet/src/bin/serve.rs`) 테스트·e2e 는 아무도 안 쓴다 — 우려했던 「데모 편의 붕괴」의 실제 반경은 `deploy/run-local-stack.ps1` 하나였고, 거기에 `FLEET_STUB_ROBOTS = "2"` 를 **명시**해 해소했다(개발 하네스가 바로 이 손잡이의 청중이다) |
| **S5** | **실행 바의 뜻 좁히기** — 솔루션이 켜지 않은 시뮬레이터는 `POST /control/start` 로도 켤 수 없다(409). 로케일 문구를 「시작」 → 「재개」 계열로 재검토(개념설계 §9.4 pause/resume) | S1 · S2 | Planned |
| **S6** | **실기동 관통** — 솔루션 시작 → 오더 시뮬 발행 개시 · 정지 → 멎음 · 라이브 솔루션에서는 시뮬레이터가 붙지 않음. `deploy/run-local-stack.ps1` 동반 갱신 | S1~S5 | Planned |

## 결정 · 함정

- **S4 가 데모 편의를 깬다.** 지금 `FLEET_STUB_ROBOTS=2` 는 Fleet 을 띄우면 로봇이 보이게 해 주는 자리이고,
  e2e·수동 확인이 여기 기대고 있을 수 있다. **먼저 어디가 기대는지 세고**(테스트·스크립트·문서), 대체가
  InitFleet 인계로 성립하는지 확인한 뒤 뒤집는다.
- **S1 의 원 주석이 말한 우려는 정당하다** — *"idle 로 뜨면 기동 실패와 구분이 안 된다"*. 뒤집으면서
  **구분 수단을 같이 세워야 한다**: `/state` 가 `running=false` + `config_source` + 결속을 함께 말하면
  「떠 있고 대기 중」과 「안 떠 있음」이 갈린다.
- **agent 원장과의 관계**: order-sim 은 첫 관리 대상 SW 다(TASK-064 ②). 프로세스 기동/정지는 agent 가
  계속 쥐고, 이 TASK 는 **그 위에 발행 개시를 얹는다**. 두 손잡이의 뜻이 겹치지 않게 문구를 가른다.
- **`probe-fleet-interface-stub` 은 은퇴하지 않는다** — 테스트 stub 으로 남는다(TASK-130). 거취 재결정은
  `servers/simulation` 도입 시(MS-006).

## 관련

- **ADR-070**(이 TASK 의 근거) · [design_decisions_simulation_start_trigger.md](../../03_design_artifacts/design_decisions_simulation_start_trigger.md)
- TASK-180 **S13**(소유권 계약 · 추가 다이얼로그) — 한 벌로 간다
- MS-006 · TASK-052 · TASK-130 · TASK-163 · TASK-164 (단계 C)
- 이월 B33 · B11 · B27
