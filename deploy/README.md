# Probe Data Tier (dev)

Local persistence backends for the Solution server and the robot's recordings. Defined in [`docker-compose.yml`](./docker-compose.yml).

| Service | Image | Port | Role | Ref |
|---------|-------|------|------|-----|
| `postgres` | `postgres:16` | 5432 | Solution-server RDBMS (plain — the Fleet TimescaleDB is a separate per-instance service, ADR-003 Amendment 1, added with its first consumer) | data_model.md §2 |
| `influxdb` | `influxdb:2.7.12` | 8086 | Robot/sim sensor time-series | data_model.md §5.2 |
| `grafana` | `grafana/grafana:11.3.1` | 3000 | Dashboards | — |
| `redis` | `redis:7.4.10-alpine` | 6379 | Fleet event fanout + Live Rewind buffer (ADR-003 layer 2) | data_model.md §4 |

## Dev-infra policy (#120)

**This compose file is the only supported way to run third-party infra for
development.** Native installs of PostgreSQL/Redis/InfluxDB are neither
documented nor verified — the integration suites (`PROBE_REQUIRE_DB=1`), the
E2E database, and the rewind buffer are all exercised against these images
only.

- **Image tags are fully pinned** (patch level). Bump a tag in a commit of its
  own, and only after the gates ran against it — a floating tag (`redis:7`)
  hands different machines different minors.
- The pin covers infra supply, not the code loop: `cargo build`, unit tests,
  and the client checks (`tsc`/`eslint`/`vitest` unit) still run without
  Docker.

## Quick start

```bash
cd deploy
cp .env.example .env        # edit secrets before any non-local use
docker compose up -d
docker compose ps           # wait for all services (healthy)
```

These ports are open on every interface of the machine, as other hosts of a development setup
use them, and the default passwords are public: change them in `.env`, or keep the machine off
untrusted networks. Redis has no password at all.

Defaults (from `.env.example`):

- PostgreSQL — `postgresql://probe:probe@localhost:5432/probe_solution`
- Fleet TimescaleDB — `postgresql://probe:probe@localhost:5433/probe_fleet`
  (order ledger, ADR-077; its own instance, never the Solution database)
- InfluxDB — <http://localhost:8086> (org `probe`, bucket `robot_telemetry`)
- Grafana — <http://localhost:3000> (`admin` / `admin`)

## Demo

[`demo.py`](./demo.py) runs a whole reference site with one command: data tier, servers, virtual
robots, orders and console, without TLS, on databases of its own
([`docker-compose.demo.yml`](./docker-compose.demo.yml), bound to this machine alone, gone with
`--stop`). It is what the repository's quick start uses, and the stack below is what development
uses. Their servers share their ports, so stop one before starting the other.

## Local 3-process stack

With the data tier up, [`run-local-stack.ps1`](./run-local-stack.ps1) brings up the
three shipping server processes so an order goes out and comes back in one real
system — order-sim publishes over **mTLS** to the Fleet's `OrderService`, the
Fleet admits, mints missions, dispatches to its in-process stub robots, and the
order reaches `Completed`.

```powershell
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1            # mTLS (default)
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Plaintext # cert-free dev loop
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Stop      # tear down
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -RestartFleet # kill only the Fleet mid-flight, restart it on the same ledger
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -ResetLedger  # full start on an emptied dev ledger
```

The order ledger outlives a full start: the previous run's unfinished orders
are restored, and the ones bound to stub robots (new ids every start) fail
after the claim window and are reported. The start banner says how many are
waiting. `-ResetLedger` empties the whole dev ledger first (every order, finished ones included, with its events); it acts
on the compose dev database `probe_fleet` only. `-RestartFleet` prints the
restarted Fleet's `restart recovery:` banner.

Watch the round-trip on the Fleet's Redis event stream — each order event is
a copy of a committed ledger row (`OrderReceived`, then one `OrderStatus` per
report, with the ledger `seq`):

```powershell
docker exec probe-redis redis-cli --raw XREVRANGE probe:fleet:events + - COUNT 300 | Select-String -Context 0,1 '^OrderStatus$'
```

Secrets (JWT, OTA signing key) and logs land in the gitignored `storages/local-stack/`.

### Solution-driven scenario (SyncSimulation, TASK-067, ADR-043)

By default order-sim runs the `ORDER_SIM_SCHEDULE` file fallback. The production
path is the other way: a scenario lives in the Solution DB and the Solution
**pushes** it to order-sim over gRPC (`SyncSimulation`) when a solution is
`Running(Simulation)` and its active simulation job is edited. The stack now wires
this — non-conduit runs pass `ORDER_SIM_GRPC_URL` (and, under mTLS, the client
cert) to the Solution, so a push reaches the real order-sim at `21081`.

The end-to-end verification is [`client/e2e/simulation-sync.spec.ts`](../client/e2e/simulation-sync.spec.ts):
with the stack up (real order-sim, not browser-mocked) and `E2E_ORDER_SIM_LIVE=1`,
creating a reservation on a `Running(Simulation)` solution flips the real
order-sim's `/state` `config_source` from `file` to `sync` and binds it to that
solution. This closes the gap `order-simulation.spec.ts` left as "화면 반영(/state)
은 실환경 검증의 몫" — that suite mocks order-sim and only checks the Solution-DB
edit store; this one drives the real gRPC push.

### Simulated robots over conduit MQTT (ADR-053, ADR-070)

Robots join the fleet over MQTT, reaching it only through the broker the fleet
embeds (ADR-053). `-Conduit` scripts that: it swaps order-sim for the drive
simulator `robot-sim-serve`, which runs two virtual robots in one process — each
the robot server's own robot (control, safety, transfer and fleet link) on virtual
devices — embeds the broker (`CONDUIT_MQTT_LISTEN`), runs 0 stub robots, and
tasks the robots from `DEMO_PATROL`.

```powershell
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit            # two robots over mTLS
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext  # cert-free dev loop
```

| Robot | Id with no robot instance | Starts at | World node |
|---|---|---|---|
| `CONDUIT-01` | `11111111-1111-1111-1111-111111111111` | (14, 30) | `N-WH-N` |
| `CONDUIT-02` | `22222222-2222-2222-2222-222222222222` | (14, 10) | `N-WH-S` |

The fleet and Solution know a robot by its robot instance id. As it starts, the
script looks each serial's instance up in the Solution database and runs the robot
under that id, so the name, capabilities, settings and overrides Solution keeps
reach it. A Solution with no such instance yet gives the ids above, on no roster:
**start the stack again once a seed has made the instances** — the seed ends by
saying so, and `deploy/drills/drill_preflight.py` stops on it. The ids in use are in
`storages/local-stack/stack.robots`; `-RestartFleet` connects the same ones.

Their model is `deploy/robot-sim/dev-amr.toml` (the virtual default with a PIO
module, a conveyor and its transfer face). The script writes the simulator's
roster to `storages/local-stack/robot-sim-roster.toml` — which robots, where each
starts, its certificate — and each robot keeps its lifetime counters under
`storages/local-stack/robot-sim-data/<robot id>/`. The roster's format is in
`servers/robot-sim/src/roster.rs`.

`-Conduit` runs the broker over **mTLS** by default (ADR-053): the embedded broker
requires a client certificate and keeps each robot to the topics of the robot its
certificate names (`/tenants/<robot id>/…`). Each robot presents its own
certificate, `deploy/certs/robot-<id without hyphens>.crt` — a service
certificate names no robot and is refused. The script issues a missing one under
the existing CA; by hand:

```powershell
cargo run -p probe-tls --bin probe-cert-issue -- --out deploy/certs --robot <robot id>
```

The fleet presents nothing: it reaches its own broker in-process, not through the
listener. Pass `-Plaintext` for the cert-free loop, where the broker confines
nobody. Watch `storages/local-stack/robot-sim.log`: the robots drive their tasks
and report them done (`fleet link: task … done`). A robot re-dials the broker
persistently, so `-Stop` then restarting **only** the fleet lets it rejoin and be
tasked again. A robot that reaches for another robot's topic is disconnected by
the broker, and the fleet log names the client and the topic.

The conduit stand-in robot (`conduit-robot`) stays a test double for the fleet's
own tests and drills (ADR-070); the stack no longer runs it.

Robots fetch the layout they drive on from the fleet's bundle listener
(ADR-087): `CONDUIT_FILES_LISTEN` binds it (the local stack uses
`127.0.0.1:8443` with `-Conduit`) and every handover names
`<base>/files/v1/layout/<sha256>`. The base is the bound address unless
`CONDUIT_FILES_URL` names the one robots reach (required when binding `0.0.0.0`
or `::`; in a redundant pair each fleet names its own). Over TLS it requires
`PROBE_TLS_CLIENT_CA` like the broker and serves only robot certificates
(Organization = the robot's tenant); a service certificate gets 403. `Range`
resumes a broken fetch. A standby fleet does not open it.

현장 운영(포트 · 환경 변수 · 인증서 · 방화벽)은 아래 [로봇용 꾸러미 리스너](#로봇용-꾸러미-리스너--관제-adr-087)
절, 계약은 `interface_contract.md` §3.3.1 · §4.7 이다. 예약 · 받기 · 교체 · 켜기를 끝에서 끝으로 보는 드릴 =
`deploy/drills/layout_rollout_drill.py`(평문 conduit 스택 · 준비 명령은 파일 머리).

**로봇의 인계와 투입 조건 (ADR-088).** 로봇은 연결 · 부팅마다 출생 신고(`announce` · 계약 판 · 부팅 세대 ·
장착한 부착물 능력)를 하고, 관제는 그때의 인계 전체(`InitRobot` · 걸린 비상정지 · 설정 · 레이아웃)로 답한다.
로봇은 그 부팅의 인계를 받기 전에는 일을 받지 않는다(`no_handover`). 관제는 인계 뒤에도 투입 조건이 맞을 때만
새 일을 준다 — 계약 판 · 켠 레이아웃 · 로봇 시계 · 짐 · 부착물 능력과 로봇 상태(모드 · 고장 · 측위 · 작업을
막는 알람). 막는 이유는 콘솔의 로봇 팝업 「투입 조건」과 콘솔 프레임 `RobotLive.intake` 에 보인다(판정할 입력이
없는 항목은 `not_judged`). 재부팅으로 작업을 잃고 돌아온 로봇의 주문은 관제가 끝내거나(다시 보내 완료 · 상위에
실패 보고) 사람에게 보류한다.

- 시계 문턱 = `GET` / `PUT /config/clock-tolerance`(관리자 이상 · 기본 경고 1 s · 투입 중지 5 s · 콘솔 관제 설정
  「로봇 시계」). 관제 호스트와 현지 시간대만 다른 로봇은 알람만 서고 일은 그대로 받는다.
- 걸린 비상정지 = 솔루션을 즉시 정지로 세우면 관제가 비상정지를 걸어 두고, 걸린 동안 돌아오는 로봇도 인계로
  비상정지에 선다. 푸는 것은 두 단계다(관리자 · ADR-088): 해제 `POST /estop/release` 로는 아무도 움직이지 않고,
  전체 재개 `POST /estop/resume` 를 받은 로봇이 저마다 안전할 때 움직인다. 배선된 비상정지 · HW 프로텍션 · 고장이
  남은 로봇과 자동이 아닌 로봇은 차량에서 푼다.
- 출생 신고를 하지 않는 옛 로봇 · 섞인 버전의 동작 = `interface_contract.md` §4.7 「인계의 섞인 버전」.

끊긴 동안의 비상정지 · 작업 중 재부팅 · 잃은 일시정지 · 내준 길의 노드에 옮겨 놓인 로봇(그림자 일시정지)을 실제 스택에서 보는 드릴 = `deploy/drills/handover_drill.py`
(판마다 스택 기동 인자가 다르다 · 파일 머리). 시뮬레이션의 즉시 정지 → 관제의 걸린 비상정지 → 콘솔의 관리자 해제를
실제 스택에서 보는 드릴 = `deploy/drills/estop_latch_drill.py` — Solution 은 시뮬레이션을 라이브 관제의 주소에
붙이지 않으므로, 드릴의 관제는 다른 gRPC 포트로 띄운다(`run-local-stack.ps1 -FleetGrpcPort`). 콘솔의 관제 화면은
라이브 솔루션의 관제만 그리므로, 띠는 스택을 라이브 설치본으로 다시 띄운 뒤에 보인다(걸쇠는 관제 재기동을 넘어 남는다).

#### Equipment ports end to end (ADR-085)

A pick at a port where the robot runs the port's protocol needs a world that
carries the protocol body, which only a promotion assembles, and a live solution
needs a fleet install. `seed-protocol-port.ps1` prepares both over the Solution
REST API of a running stack and is safe to run again; the demo solution is left
alone.

```powershell
powershell -ExecutionPolicy Bypass -File deploy/run-local-stack.ps1 -Conduit -Plaintext -NoPatrol
powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext
```

It signs in as the bootstrap `developer` seat (registering the stand-in fleet
package needs the Developer role), and makes: a fleet install named after this
host pointing at the local fleet; a robot model with `pio_rf` and the stack's two
robots `CONDUIT-01` and `CONDUIT-02` under it; the payload type `pallet`, which the
solution declares (an order of a type it does not declare is refused); and on a
blank background a cell
per robot — the node it starts on, a conveyor whose port hands a payload over
(the standard transfer protocol) and one whose port takes it (the standard load
protocol):

| Cell | Start node | Pick port (node) | Drop port (node) |
|---|---|---|---|
| 1 | `N1` (14, 30) | `pl-1-A1` (`N2` 18, 30) | `pl-2-A1` (`N5` 10, 30) |
| 2 | `N3` (14, 10) | `pl-3-A1` (`N6` 18, 10) | `pl-4-A1` (`N7` 10, 10) |

Beside cell 1 stands a two-level rack that trades no signals (the standard
signal-less protocol, medium `NONE`): its dock `N8` (14, 31.5) off `N1`, the
lower port `pl-5-A1` at 300 mm and the upper `pl-5-A1-L2` at 1300 mm, as on the
demo world's racks. Only a fork works it, so it is the first robot's when the
stack runs with `-Fork`.

Solution `dev-robot-cells` on that background is promoted and started; it takes
the fleet install over from the live solution on the same background, which the
script stops first (an order left under way there keeps it stopping — cancel it
and settle its mission, below). A robot server takes a new world only at its
start, so restart the stack once the solution first goes live. A fleet started
later picks this solution at its handover, because the install carries this
host's name. The restart also gives the robots the ids of the instances the script
made. The script prints an order per cell, a pick at its transfer port and
a drop at its load port.

A live solution is never drawn again, so a database seeded before the layout
changed keeps the old one. `-Redraw` draws it again: a draft copy named
`dev-robot-cells` takes the seed's layout and is promoted, which stops the live
one and retires it. Restart the stack afterwards, as for a first promotion.

```powershell
powershell -ExecutionPolicy Bypass -File deploy/seed-protocol-port.ps1 -Plaintext -Redraw
```

`deploy/drills/robot_sim_orders.py` runs the whole round on top of the seed: it
restarts the stack, orders a pick and a drop per cell, and checks that both
orders complete with each payload at its drop port and each robot backed out of
its own cell's drop dock to the dock's entry node, the cell's start node — or, with `--equipment error:4`, that both fail at the pick with
the payload still at the pick port.

With `--fork` the stack runs with `-Fork` and the first robot picks at the
rack's lower level and drops at its upper one, then stands at the rack dock's
entry node; the second keeps its cell.

```powershell
python deploy/drills/robot_sim_orders.py --equipment normal
python deploy/drills/robot_sim_orders.py --equipment error:4
python deploy/drills/robot_sim_orders.py --fork
```

`-NoPatrol` keeps `DEMO_PATROL` off the robots, and `-RobotEquipment` picks
the simulated equipment at every port (the PIO module's `scenario` in the model): `normal`, `stall:N` (never reaches step N),
`error:N` (raises its error at step N), `silent` (out of reach), `misplaced` (no payload to pick, the place to drop on taken) or `midway` (the payload stops part way,
and the equipment moves it on once the robot is told to finish from there). With
`-RobotEquipment error:4` the pick fails before the transfer with the payload
still on the equipment: the order fails, its status names the port, the phase
and the cause (`equipment_failure`), and the robot is free for the next order.
A failure that leaves the payload aboard, or where it is not known, holds the
mission instead, and the robot takes no other work until a person resumes or
settles it: `GET /missions/held`, then `POST /missions/{id}/settle` with a body
such as `{"outcome":"returned_to_origin"}`, both on the fleet's port 8081 with a
signed-in token.

> **Ephemeral-port note (ADR-057, F1 resolved #173):** every listener this stack
> binds now sits below **every OS's** dynamic range — Linux `32768–60999`,
> Windows/macOS `49152–65535` — so neither an outbound source-port steal
> (`WSAEADDRINUSE 10048`) nor a WinNAT/Hyper-V exclusion (`WSAEACCES 10013`) can
> break a bind. New defaults: Fleet gRPC `21061`, order-sim `21071/21081/21091`,
> Solution agent `27420` / fleet-signal `27421`, agent discovery `27411` / control
> `27412`. Fleet WS `8081` and Solution HTTP `8080` were already below the range.

## Applying the Solution schema

The Solution server owns the PostgreSQL schema as `sqlx` migrations
(`servers/solution/migrations`). With the data tier up:

```bash
# From the repo root, with DATABASE_URL pointing at the postgres container.
export DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
cargo run -p probe-solution-server --bin solution-migrate
```

This applies every pending migration (data_model.md §2); the server also applies
them itself on boot. Verify:

```bash
docker compose exec postgres psql -U probe -d probe_solution -c '\dt'
```

The Solution server's database pool reads these; unset keeps the default.

| Variable | Meaning |
|---|---|
| `DATABASE_POOL_MAX` | Connections kept at most. Default 5; 0 stops the server at startup |
| `DATABASE_ACQUIRE_TIMEOUT_SECS` | How long a request waits for a free connection before it fails. Default 30 |
| `DATABASE_IDLE_TIMEOUT_SECS` | An idle connection is closed after this. Default 600 |
| `DATABASE_STATEMENT_TIMEOUT_SECS` | The database cancels a statement running longer than this, so a slow database fails requests instead of queueing them. Default 60; 0 = no limit. Migrations run on their own connection without it |

Statements slower than one second are logged as warnings (the `sqlx` default).

Sign-in goes by these until an administrator saves a value from the console
(`PUT /api/v1/settings/{key}`): a saved value is kept in the database and replaces
the variable from the next sign-in or refresh, at later starts too. The variables
are not held to the ranges. Tokens already issued keep the lifetime they have.

| Variable | Setting | Meaning |
|---|---|---|
| `AUTH_MAX_FAILED_LOGINS` | `auth.max_failed_logins` (3 – 20) | Consecutive failed sign-ins that lock an account. Default 5 |
| `AUTH_LOCK_DURATION_SECS` | `auth.lock_duration_secs` (60 – 86400) | How long it stays locked. Default 900 |
| `AUTH_ACCESS_TTL_SECS` | `auth.access_ttl_secs` (300 – 3600) | How long an access token lasts; a changed role or a deleted account counts from the next refresh. Default 900 |
| `AUTH_REFRESH_TTL_SECS` | `auth.refresh_ttl_secs` (7200 – 2592000) | How long a refresh token lasts: how long a console nobody uses stays signed in. Default 604800 (7 days) |

## Fleet order ledger (ADR-077)

The Fleet owns its TimescaleDB (`probe-timescale`, host port 5433) and its
schema as `sqlx` migrations (`servers/fleet/migrations`, schema `ledger`). The
Fleet applies them itself on boot — there is no separate migrate step.

| Variable | Meaning |
|---|---|
| `FLEET_LEDGER_DATABASE_URL` | The order ledger, e.g. `postgresql://probe:probe@localhost:5433/probe_fleet`. Unset or unreachable at boot prints `order ledger: UNAVAILABLE`: the Fleet boots and drives robots, but refuses every new order (gRPC `UNAVAILABLE`, `POST /orders` 503) so the upstream keeps it and resends. An unreachable ledger is retried in the background (1 s doubling to 30 s) and intake opens without a restart once it answers (`… — order intake OPEN`); unset stays refused |
| `FLEET_LEDGER` | `off` accepts orders without a ledger, in memory only — lost on restart. Development and tests only; the banner says `order ledger: OFF … VOLATILE INTAKE`. Any other value is a startup error |
| `FLEET_HA`, `FLEET_HA_DB`, `FLEET_LEASE_TTL_SECS` | Automatic failover of a redundant pair: `off` (default), `external` or `builtin`; one ledger database for both fleets (`shared`, default) or one each (`replicated`); and how long the active fleet's lease lasts after a renewal (whole seconds, default 10, at least 5) — about how long nothing drives the robots once the active fleet is lost. Read once, at startup. With `FLEET_HA` off the lease length is not read, and `replicated` still says whose standby the database has: while `FLEET_PAIR_ID` names a pair, the Fleet keeps its database's `synchronous_standby_names` in step with the other host's database — emptied when that one is gone, so that orders are still taken (alarm `fleet_standby_lost`), and set back once it streams again — and with `FLEET_PAIR_ID` empty it empties the list the pair had set, once, as it starts. The pair's list is `FLEET_SYNC_STANDBY_NAMES` (default `*`); a Fleet out of its pair leaves any other list alone, so a site that then replicates its database for itself lists its standby by name, or sets `FLEET_HA_DB` to `shared`. The ledger's account needs the right to change the setting (`ALTER SYSTEM`) and to call `pg_reload_conf()`; while the list cannot be settled at startup, the ledger counts as unreachable. When a pair goes from `replicated` to `shared`, empty the list by hand on the database that is kept, with both Fleets stopped (`ALTER SYSTEM SET synchronous_standby_names = ''`, then `SELECT pg_reload_conf()`): a `shared` Fleet leaves it alone, and a list that waits for a database that is gone holds every order. An administrator saves them for a solution's pair from the console (`PUT /api/v1/fleet-pairs/{id}/settings`, a lease of 5 – 300): the saved values go to each host with its next install of the fleet — of a new version, or of the one it runs, which is then started again on them — and are laid over what the host has, so its other variables stay. The pair's id goes with them (`FLEET_PAIR_ID`, which a `replicated` fleet does not start without). Both hosts must have the same: until then the pair may not fail over, and where the two fleets would not wait for each other (failover on and off, `shared` and `replicated`) an install or a start of one is refused until the other host's fleet is stopped. `GET /status` of each fleet says what it runs on (`pair_settings`) |
| `FLEET_HISTORY_DATABASE_URL` | Not used yet: the ops history is a SQLite file under `REWIND_DIR`. Meant for the ops-history database, by default the ledger URL |
| `FLEET_LEDGER_RETENTION_DAYS` | How many days a finished order stays in the ledger. Default 90; zero, negative or not a whole number stops the Fleet at startup. An hourly sweep (and one when the ledger is reached) deletes older finished orders with their events and frees their external ids; an unfinished order, or a finished one whose final status the upstream was never sent, is never deleted. `GetOrderStatus` answers `NOT_FOUND` for an order past the period even before the sweep removes it. An administrator can change the period from the console while the fleet runs (`PUT /config/retention`, `order_retention_days`, 7 – 3650): a saved value is kept in the fleet database and replaces this variable, at later starts too. This variable is not held to that range |
| `FLEET_RECOVERY_CLAIM_S` | The claim window a run starts with (seconds, sim time; default 120). After a restart, how long a restored mission under way waits for its robot to report it before it fails and its order is reported failed, counted from the solution's handover (from boot when no `FLEET_SOLUTION_SIGNAL_ADDR` is set). A robot not heard keeps the way it was let drive and the work it may have taken past this time too; an alarm (`robot_comms_lost`) names it from then on, until it is heard or taken off the roster. An administrator can change this wait from the console while the fleet runs (`PUT /config/comms`, `restart_claim_secs`, 30 – 1800): a saved value is kept in the fleet database and replaces this variable, at later starts too. This variable is not held to that range. It also sets how long a robot heard reporting none of its work or move is given before that is ended or sent again, at any time; the console value does not change that |
| `FLEET_NEW_PLACE_WAIT_S` | How long (seconds) a robot is heard before the Fleet believes where it says it is, when that is not where the Fleet last knew it to be: a robot new to the ledger, or one moved while it was off. It is sent nowhere meanwhile, and its place then has to hold for 3 s. A robot found where it was known waits for nothing, so a restart of the Fleet alone costs no robot this. Default 60; the local stack and the drills set less, as they start on an empty ledger. An administrator can change this wait from the console while the fleet runs (`PUT /config/comms`, `new_place_wait_secs`, 30 – 600): a saved value is kept in the fleet database and replaces this variable, at later starts too. This variable is not held to that range |
| `FLEET_MAX_LIVE_ORDERS` | How many live orders the Fleet holds before it refuses new ones (`QUEUE_OVERFLOW`). Unset, twice the robots and at least 200. An administrator can change it from the console while the fleet runs (`PUT /config/intake`, `max_live_orders`, 10 – 5000, or `null` to follow the robots): a saved choice is kept in the fleet database and replaces this variable, at later starts too. This variable is not held to that range. However low the number, orders the Fleet holds stay |
| `FLEET_OFF_GRAPH_SIZE_FACTOR`, `FLEET_OFF_GRAPH_TOLERANCE_M` | How far a robot may stand from the route network before it raises `off_graph` and is given no work: times its model's longer side (default 1.5), and in metres for a model with no size (default 1.0). An administrator can change either from the console while the fleet runs (`PUT /config/network`, `off_graph_size_factor` 0.5 – 3, `off_graph_tolerance_m` 0.3 – 3): a saved value is kept in the fleet database and replaces its variable, at later starts too. The variables are not held to those ranges |
| `FLEET_WORLD_SWAP_PARK_LIMIT_M` | How far along the current routes an idle robot may be moved onto the new network before a world swap (default 10 m). Changed from the console like the two above (`PUT /config/network`, `world_swap_park_limit_m`, 1 – 100) |
| `FLEET_SIGNAL_MAP_MINUTES`, `FLEET_SIGNAL_CELL_M`, `FLEET_SIGNAL_RETENTION_DAYS` | The map of the robots' wireless signal (`GET /signal/cells`, `/signal/zones`, `/signal/drops`): how often what the robots reported is added to it (whole minutes, default 10, at most 1440 — a Fleet that is lost takes up to that long of it along), the side of its cells (whole metres, default 2, at most 10 — a map with another cell size starts empty and leaves the old one be), and how many days it and the link drops are kept (default 90, at most 3650). Out of range stops the Fleet at startup. The map is only shown: traffic, assignment and speed never read it |
| `FLEET_HANDOVER_DEADLINE_SECS` | With `FLEET_SOLUTION_SIGNAL_ADDR` set, every boot waits for its solution's handover (`InitFleet`) before it takes orders (gRPC `UNAVAILABLE`, `POST /orders` 503 — `fleet is starting`) or assigns work; `GET /status` shows `awaiting_handover`. Past this many seconds (default 30) a Fleet with a boot world (`WORLD_IR_PATH`) goes on with it; one without raises one Warning for why it still waits and keeps asking: `fleet_handover_unknown_install` (Solution has no install with the id the fleet gave — `PROBE_SW_INSTANCE_ID`), `fleet_handover_ambiguous` (the fleet gave no install id and its host has several fleet installs in use), `fleet_handover_unreachable` (Solution did not answer), or `fleet_handover_overdue` when no reason is known. The handover clears it |
| `FLEET_PERSIST_PATH` | **Retired.** The SQLite restart store is gone; the ledger is the restart store. Set, it stops the Fleet at startup with a message pointing here |

An order is accepted only once its `ledger.orders` row and `OrderReceived`
event are committed; resending the same order under the same external id gets
the same receipt, a different order under a taken external id is refused
(`EXTERNAL_ID_CONFLICT: …`, `rejection_reason` `EXTERNAL_ID_CONFLICT`). The tick's status reports are written as
`OrderStatus` events first and reach `GetOrderStatus` / `StreamOrderStatus`
only after the commit; while the ledger is down they are held and retried.

**Restart (ADR-077 ⑧).** Before the first tick and before intake opens, the
Fleet reads every unfinished `ledger.orders` row back: orders a tick had taken
in return with their missions and the pins of robots that cannot report them
(ADR-052), and robots reclaim their work within the claim window
(`FLEET_RECOVERY_CLAIM_S`, or the time saved from the console);
orders only accepted are taken in by the first tick under their minted id.
Then the upstream queue hears every `OrderStatus` event committed but never
delivered (`upstream_sent_at IS NULL`, in `seq` order, marked on delivery) and
the current status of every unfinished order. The banner says what came back
(`restart recovery: restored N orders under way (M missions) and K accepted
orders to take in; …`). A ledger reached after boot does the same through the
running tick loop, and intake opens only after it. `GetOrderStatus` answers
from the ledger for an order this process has not reported on, so an order
finished before the restart still answers; `StreamOrderStatus` opens with the
restored unfinished orders and everything reported since.

**Finished orders leave memory.** Once the ledger writer has committed a
finished order's final state, the Fleet drops the order, its missions and its
robot pins; the console's order lane keeps the last 20 finished ones. The
status queue keeps every unfinished order and the newest 1024 finished ones;
`GetOrderStatus` for an older one, and a `StreamOrderStatus` opened on one by
id, are answered from the ledger (within the order retention). A
stream opened on every order starts with what the queue holds, so an upstream
that was away longer than that asks `GetOrderStatus` about what it still has
open. A restored order's payload exposure deadline keeps its wall-clock
instant: the downtime counts as exposure.

A new `fleet-epoch` header on `StreamOrderStatus` now means only that the
Fleet process restarted. order-sim then asks `GetOrderStatus` about each order
it still has open and marks orphaned only the ones answered `NOT_FOUND`.

The first start on an empty volume also creates `probe_fleet_test` for the
ledger integration suite (`deploy/timescale/010_create_test_database.sql`). A
volume created before that script existed needs it once by hand:

```bash
docker compose exec timescale psql -U probe -d probe_fleet -c 'CREATE DATABASE probe_fleet_test;'
```

## Test data hygiene (#113, 이월 A3)

The dev database used to rot on every test run, and not because the suites were
careless. Four product rules — all correct in operation — make a row outlive the
test that created it:

| Rule | Entity | Residue |
|------|--------|---------|
| logical delete (BR-SOL-05) | users | row stays as `state = 'Deleted'` |
| single-live protection (ADR-020/022) | promoted solutions | API refuses outright |
| `RESTRICT` label references (ADR-030) | organizations, backgrounds | refused while referenced |
| immutable approved record | work-instruction packs | approved packs cannot be deleted |

No amount of teardown code in a spec can get past those through the public API,
so the Solution server carries a **test-only forced-delete path** behind the
`test-support` cargo feature (`servers/solution/src/test_support.rs`).

There are two server binaries. Use the second one for E2E:

| binary | build | use |
|--------|-------|-----|
| `solution-serve` | default features | the real server; what ships |
| `solution-serve-test` | `--features test-support` | local E2E, carries the forced-delete routes |

```bash
cargo run -p probe-solution-server --bin solution-serve-test --features test-support,insecure-plaintext
```

They are separate targets rather than one binary with a flag, and
`solution-serve-test` declares `required-features`, so a default `cargo build` /
`cargo test` skips it entirely. That is deliberate: while the two shared a name,
`cargo test` rebuilt it without the feature and the next start came up looking
perfectly healthy with the routes missing. Separate filenames make that
collision impossible instead of documenting it.

- `solution-serve-test` prints a `THIS BUILD MUST NOT BE DEPLOYED` warning at
  startup. Seeing that line from `solution-serve` means someone built the
  shipping binary with the feature on.
- **Shipped builds must not use `--all-features`** — that would compile the
  bypass into `solution-serve` too. Use the default feature set.
- Without the routes the E2E setup project fails on purpose and no spec runs,
  rather than letting the suite pass while quietly filling the database.

### Server integration suites (A10)

They run against **their own database**, never the one you develop against:

```bash
export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
export PROBE_REQUIRE_DB=1
cargo test -p probe-solution-server --tests
```

The Fleet ledger suite follows the same rules against its own database:

```bash
export TEST_FLEET_DATABASE_URL=postgresql://probe:probe@localhost:5433/probe_fleet_test
cargo test -p probe-fleet-server --features serve --test ledger_schema --test ledger_intake --test ledger_restart
```

`PROBE_REQUIRE_DB=1` makes a run that forgot `TEST_DATABASE_URL` fail instead of
skipping every integration test and reporting green (that happened in #109 and
#112). Create the database once with
`CREATE DATABASE probe_solution_test OWNER probe;` — migrations apply
themselves on connect.

Two properties hold together, and both are load-bearing:

- **The dev database is never touched.** The fixture refuses a
  `TEST_DATABASE_URL` whose database does not end in `_test` — one run aimed
  at `probe_solution` left 55 users and 62 packages in the UI lists (#203 → B66),
  and nothing downstream could tell them from real data.
- **The test database does not grow.** Every row a test creates is named
  through `common::name` / `common::stable_name`, which puts it in that test
  binary's namespace (`t-<suite>-…`), and the fixture reclaims exactly that
  namespace *before* the first test — not at teardown, because a panicking
  `#[tokio::test]` never reaches a trailing cleanup call. So the database holds
  one run's worth of rows forever: the criterion is **delta 0 between runs**,
  not an empty database.

Reclaiming per suite (rather than truncating) is what keeps binaries safe to
run concurrently — they share one database, so a broader purge would delete a
sibling suite's live fixtures mid-run.

### Cleaning up what already accumulated

```bash
node deploy/purge-test-data-api.mjs            # dry run — prints what it would remove
node deploy/purge-test-data-api.mjs --apply    # actually remove
# both need a running `solution-serve-test`
```

Name-pattern based, so it errs toward leaving rows alone. It is for the backlog
that built up before the forced-delete path existed; new residue means a spec is
missing its `cleanup.track(...)` wiring (`client/e2e/fixtures.ts`).

## Demo world (`examples/`, B11)

Two checked-in assets stage the canonical demo site (an anonymized automotive
parts/assembly floor, 60 × 40 m):

- `examples/auto-assembly-60x40.dxf` — the background drawing. Generated, not
  sourced (`cargo run -p probe-solution-server --example gen_example_dxf`); a
  parser pin test guards it (`servers/solution` cad tests).
- `examples/demo-world.ir.json` — the demo world IR (milk-run route graph,
  zones, charge docks). **One file, two consumers**: the E2E seed
  (`client/e2e/seed.setup.ts`) builds the live solution's overlay/world pack
  from it, and the Fleet runner routes on it — so the graph the console draws
  and the graph the fleet plans on cannot drift apart. Pin test:
  `servers/fleet/tests/demo_world.rs`.

The E2E seed publishes the background and promotes/starts the `demo-1층-운영`
solution idempotently. To see robots actually drive the graph, run the Fleet
server with the same IR (+ the patrol driver):

```bash
JWT_SECRET=<same as Solution> \
WORLD_IR_PATH=deploy/examples/demo-world.ir.json \
DEMO_PATROL="N-C3,N-WH-N,N-SHIP,N-WH-S" \
REDIS_URL=redis://localhost:6379 \
cargo run -p probe-fleet-server --features serve,insecure-plaintext --bin fleet-serve
```

`DEMO_PATROL` keeps one navigate mission cycling through the listed nodes
whenever the fleet is idle; the second sim robot starts low on battery, so the
fleet-managed charge cycle (dock approach → `Charging` station) also shows up
on its own.

`FLEET_MAX_LIVE_ORDERS`(위 표)는 받아 둘 주문 수를 정한다(ADR-043 ⑥). 로봇
수보다 작으면 정상 부하를 거부하므로, 비워 두면 로봇 수의 두 배(최소 200)를
따른다. 기동 배너의 `order intake: up to …` 가 적용값을 말한다.

`FLEET_TICK_REPORT=<path>` 는 관제 루프의 틱 시간을 단계별로(루프 한 바퀴 ·
명령 · 틱 · 코어와 그 안의 교통 · 충전 · 배정 · 대기 노드 찾기 · 원장 보류 ·
로봇 응답 · 원장 제공 · 팬아웃) 그 파일에 1 초마다 통째로 다시 쓴다
(`{"phases": [{"name", "interval_us", "ticks", "overruns", "wake", "exec",
"response"}], "window_secs": 60, "window": {"index", "phases"}}` · µs 분포).
`phases` 는 시작부터의 누적이고, `window` 는 마지막으로 닫힌 60 초 창 하나뿐이다
(1 부터 번호 · 첫 창이 닫히기 전엔 `null`) — 누적 분위수는 가를 수 없으니 부하가
도중에 바뀌는 주행(교착 · 주문 멈춤)은 창으로 읽는다. 단계 하나의 꼴은 로봇의
`PROBE_TICK_REPORT` 와 같고 변수 이름만 다르다 — 한 환경을 모든 프로세스에 넘기는
스택에서 둘이 같은 파일을 쓰지 않게. 비워 두면 시계를 읽지 않는다.

### Order Simulation server (TASK-066 ①·②-a)

The Fleet always listens for orders on the gRPC `OrderService`
(`proto/order.proto`, same port as `FleetService`). The shipped upstream
stand-in is a **separate process** — that is the point: an MES that lives
outside our address space is what makes clock skew, ordering, duplicates, and
reconnection testable at all (ADR-033).

```bash
ORDER_SIM_SCHEDULE=deploy/examples/demo-order-schedule.json \
JWT_SECRET=<same as Solution/Fleet> \
FLEET_GRPC_URL=http://127.0.0.1:21061 \
ORDER_SIM_RATE=1 \
cargo run -p probe-order-sim-server --features serve,insecure-plaintext --bin order-sim-serve
```

**시나리오의 집은 이제 Solution DB 다 (ADR-043, TASK-158).** 위의
`ORDER_SIM_SCHEDULE`/`ORDER_SIM_RATE`/`ORDER_SIM_SEED`/`ORDER_SIM_CANCEL_RATE`
는 **미소속 폴백**이다 — Solution 없이 단독 데모를 돌릴 때만 쓰인다. 정식
경로는: 주문 시뮬 뷰(또는 `/simulation-jobs` API)에서 예약을 편집하면 저장이
`SyncSimulation`(gRPC, `ORDER_SIM_GRPC_ADDR` 기본 `0.0.0.0:21081`)으로 밀려
**재시작 없이 다음 발행 판정부터** 선다. Solution 쪽은 `ORDER_SIM_GRPC_URL`
(예: `http://127.0.0.1:21081`)로 시뮬레이터를 가리키고, push 는
`Running(Simulation)` 솔루션에만 간다(B33). `ORDER_SIM_SCHEDULE` 을 아예 빼면
빈 채로 떠서 배너가 `waiting for SyncSimulation` 을 말한다. 재시도는
`POST /solutions/{id}/sync-simulation`, 발행 저널과 `/state` 에는 시나리오
`snapshot_hash` 가 실린다(재현 = seed + hash).

Its unit is a **reservation**, not a global period: a real site has one
publishing rule per source station, each with that station's own work cycle
(`1번 포트 → 4번 포트 every 10 min`, `2번 포트 → 4번 포트 every 12 min`, …).
`demo-order-schedule.json` holds three such rules over `demo-world.ir.json`
node ids, with short periods so a demo shows something; `ORDER_SIM_RATE` scales
them (`10` runs a 10-minute cycle in one minute). `ORDER_SIM_SEED` pins the
jitter (BR-004 — same seed, same sequence).

With it running, the console's 주문 lane fills for the first time: 배정됨 /
미배정 count real orders, and `OrderReceived` / `OrderCompleted` appear on the
timeline. `DEMO_PATROL` and the order simulator can run together — patrol only
submits when the fleet is otherwise idle.

#### `extra_json` — the upstream's own data, carried not read (②-b2, ADR-036)

A reservation may carry an `extra_json` object: whatever that station's upstream
needs the robot to know and Probe does not model — a lift height, a recipe id, a
lot number. `demo-order-schedule.json`'s 회수 라인 rule has one, so the
passthrough is visible on any demo run.

It travels **주문 → 임무 → 모든 태스크 → 로봇** without being interpreted: the
fleet reads none of its keys, neither to admit the order nor to route it. On the
robot side it arrives under `TaskSpec.parameters["host_extra"]` — one reserved
key, because `parameters` also holds keys we authored (`target_x`, `target_y`,
`route_points`) and an upstream that happened to send one of those would
otherwise overwrite the navigation target.

To watch it arrive, publish by hand and read the dispatch:

```bash
grpcurl -plaintext -d '{"source_zone_id":"N-WH-N","dest_zone_id":"N-SHIP",
  "payload_type":"pallet","extra_json":"{\"lift\":{\"height_mm\":350}}"}' \
  127.0.0.1:21061 probe.order.OrderService/SubmitOrder
```

Malformed JSON, or a top-level value that is not an object, comes back as
`INVALID_ARGUMENT` — the request never became an order, so it is not one of the
seven rejection reasons (ADR-034).

⚠ **A pure transport does not deliver it over VDA5050.** 발행 모드 A emits only
`navigate` tasks, VDA5050 hangs parameters on *actions*, and a navigate order has
none. The stub adapter reads `TaskSpec.parameters` directly and does receive it;
a real AGV will once 발행 모드 B/C bring pickup/drop-off actions.

#### `GET /state` — what the 주문 시뮬레이션 view reads (②-a)

Slice ① built the publish path; nothing could *look* at the simulator. Its
reservations, its publications and the 대조 counters lived in this process's
memory and its stdout. `ORDER_SIM_HTTP_ADDR` (default `0.0.0.0:21071`) now
serves them:

```bash
curl -H "Authorization: Bearer <access token>" http://127.0.0.1:21071/state
```

The console reaches this **directly** (`ORDER_SIM_URL`), the same way it reaches
the Fleet's `/ws` and `/rewind` — proxying it through the Solution Server would
put us in the middle of a system that is meant to be outside us. Auth is the
Solution Server's HS256 access token, verified exactly as the Fleet verifies it
(ADR-029), so **`JWT_SECRET` is now required and the process will not start
without it**. Loopback binding would not substitute: the CORS header that lets
the console read this also lets any page the operator visits reach 127.0.0.1.

One endpoint rather than three on purpose — 대조 compares numbers that must be
sampled from the same instant, and separately-fetched halves would report their
own skew as a mismatch. The response carries the reservations (with a
**sim-ms** countdown to each next firing — divide by `rate` for wall seconds),
the last 200 publications newest-first, and the cumulative counters. Those
counters are **not** derived from the ring: a bounded window that has evicted
its oldest rows would report a shrinking history as fact.

A reconcile pass asks the Fleet's `GetOrderStatus` about orders it has not seen
finish (every ~5 s, 50 per pass, the rest logged rather than silently dropped).
`StreamOrderStatus` would push this instead, but it is `unimplemented` until
slice ②-b2.

#### 거부와 취소 (②-b1, ADR-034)

The Fleet now **judges** every order the upstream hands it and answers with one
of seven reasons instead of dropping it into a log line: `FleetNotReady` ·
`ExternalIdConflict` · `QueueOverflow` · `DestinationUnavailable` · `NoRoute` ·
`NoCapableRobot` · `PositionUnknown`. They arrive on the status report, so a
refused order shows up in the 대조 view's 거부 row and in the 사유별 분포 bars.

Refusals are **caused, not dialled**: point a reservation at a node the world
does not have and every publication from it is refused with
`DestinationUnavailable`; start the fleet with no robots and orders come back
`FleetNotReady`. Making a live port unusable (so several reservations are refused
*together*) is the world-state toggle in 시뮬레이션 › 환경 — 이월 **B21**.

Withdrawal is the opposite direction and belongs to the upstream:

```bash
ORDER_SIM_CANCEL_RATE=0.2 …      # 배경 소음: 20 % of publications are withdrawn
```

An injected cancel fires at a random moment within 30 s (sim) of publication, so
some land before a robot takes the order (`BeforeStart`) and some interrupt one
already carrying (`InFlight`) — the Fleet decides which it was, because the
upstream cannot know what happened between its send and our tick. Aimed
cancellation (picking a row in 최근 발행) needs the control API — slice ②-b2.

⚠ **The queue-divergence trap is now visible rather than inferred**: at
`ORDER_SIM_RATE=10` the demo's 150/180/300 s rules fire every 15/18/30 s of wall
time, far past what two robots can absorb — `published` climbs while `completed`
crawls. That is the run diverging, not the surface lying.

### Live Rewind — recording and replay (ADR-042)

The runner records the fanout to **MCAP segment files** by default: every
domain event and one full `FleetUpdate` frame per tick land in
`storages/rewind/` (`REWIND_DIR`), in zstd-compressed segments that rotate
every 5 minutes (`REWIND_SEGMENT_SECS`) and are deleted after 24 hours
(`REWIND_RETENTION_HOURS`). The startup banner says where recording goes, or
why it is off — a silently non-recording rewind looks healthy until an
operator needs yesterday. Sealed segments open directly in Foxglove Studio
(verified #134).

The console replays through `GET /rewind/manifest` (the recording's shape —
segment time ranges, counts, runs) and `GET /rewind/window?at_ms&span_secs`
(the frames around one playback head; the server seeks via the segment's
chunk index and stitches the live tail). Both take the same bearer token as
`/ws` in an `Authorization` header. The old whole-history `GET /rewind` is
gone — transfer scales with the span watched, never with uptime.

`REDIS_URL` (optional) backs the **live tail**: the open segment has no index
yet, so the most recent minutes are served from a Redis Stream
(`docker compose up -d redis`). Entries are trimmed by age, after twice
`REWIND_SEGMENT_SECS`, or after `REWIND_STREAM_RETENTION_SECS` where that is
longer: a test run can keep its whole length in Redis, provided
`REDIS_MAXMEMORY` (1 GB by default, `noeviction`) holds it — about 27 MB a
minute with fifty robots, growing with the robot count (every frame carries
every robot). A full Redis refuses new entries: the Fleet then raises
`fleet_rewind_tail_stalled` until the stream takes writes again, and
`run-local-stack.ps1` refuses to start a stack whose retention Redis cannot
hold. The recording and the ops-history index raise `fleet_recording_stalled`
and `fleet_ops_index_stalled` the same way. The key is kept across restarts: Redis stamps each
id from its own clock, the sim time travels in the entry, and a window's live
tail reads only what the current run appended. Order events reach the stream
only as copies of committed ledger rows (ADR-077 ⑤): a copy carries its ledger
`seq` and is appended once however often it is re-sent, and what the stream
missed while Redis was down follows once it is back. The Fleet log warns
when the oldest unsent row is older than the retention (`order stream: …
beyond the stream's retention`). Without
`REDIS_URL` the fanout and sealed-history replay still work; windows just
have no live edge. `REWIND_WINDOW_MIN` is retired and refused at startup —
day-scale history now lives in the segment files, not in RAM.

## Transport security (B29 슬라이스 2, ADR-041)

**출하 빌드는 TLS 없이 뜨지 않는다.** `PROBE_TLS_CERT`/`PROBE_TLS_KEY` 가 없으면
기동을 거부한다 — ADR-029 가 `JWT_SECRET` 에 대해 정한 것과 같은 규율이다.
로컬 개발은 `insecure-plaintext` feature 로 그 판정을 뺀다(위 기동 명령들이 이미
그렇게 되어 있다). **런타임 스위치가 아니라 feature 인 것이 요점**이다 — 스위치는
현장에서 "일단 꺼 보라"는 말로 반드시 돌아온다.

### 인증서 발급

```bash
cargo run -p probe-tls --bin probe-cert-issue -- \
  --out deploy/certs --site <사이트명> \
  --host probe.site.local --host 10.0.0.5

cargo run -p probe-tls --bin probe-cert-issue -- \
  --out deploy/certs --host probe.site.local --reissue   # 회전
```

사이트 하나짜리 **사설 CA** 를 만들고 그 아래 서버·클라이언트 인증서를 낸다.
현장망에는 공인 CA 도 인터넷도 없을 수 있고, 자체 서명 + 핀은 브라우저가 매번
경고를 낸다. CA 를 한 번 신뢰해 두면 **회전은 잎사귀만 다시 발급**하면 되므로
운영자 PC 의 신뢰 설정을 다시 만지지 않아도 된다.

- 기존 CA 를 **말없이 덮어쓰지 않는다** — `--reissue` 없이 같은 폴더를 가리키면
  거부한다. 덮어쓰면 이미 그 CA 를 신뢰하도록 설정된 기계가 전부 조용히 끊긴다.
- **`ca.key` 는 배포물이 아니다.** 발급 후 다른 곳으로 옮겨 보관한다 — 그 키를
  가진 사람은 이 사이트에서 아무 신원이나 만들 수 있다.
- 개인키 파일 권한은 unix 에서 `0600` 으로 잠근다. Windows 는 ACL 축이라
  설치 절차의 몫이다.

### 환경변수

| 변수 | 쓰는 쪽 | 뜻 |
|------|---------|-----|
| `PROBE_TLS_CERT` / `PROBE_TLS_KEY` | 수신하는 모든 프로세스 | 이 서버의 신원 |
| `PROBE_TLS_CLIENT_CA` | **Fleet** | 있으면 gRPC 가 **클라이언트 인증서를 요구**한다(mTLS, B30) |
| `PROBE_TLS_CA` | Solution · order-sim | 상대 서버를 검증할 CA |
| `PROBE_TLS_CLIENT_CERT` / `PROBE_TLS_CLIENT_KEY` | Solution · Fleet · 에이전트 · order-sim · 로봇 | 우리가 제시할 신원 — 호출자 종류마다 따로(아래 표) · **로봇은 저마다 `robot-<id>.crt`** |

Fleet 의 **WebSocket** 은 클라이언트 인증서를 요구하지 않는다 — 브라우저가 닿는
표면이고, 운영자 신원은 서브프로토콜의 액세스 토큰(ADR-029)이 진다. TLS 는 바로
그 토큰이 전선에 평문으로 흐르지 않게 하려고 여기 있다.

`PROBE_TLS_CA` 를 설정한 채 `FLEET_GRPC_URL` 이 `http://` 이면 **기동이 거부된다** —
인증서를 갖춰 놓고 평문으로 나가면서 아무도 모르는 상태를 만들지 않는다.

### 서버를 TLS 로 띄웠을 때의 기동 명령

위 §기동 명령들은 로컬 평문판(`insecure-plaintext`)이다. 인증서를 발급했다면
그 feature 없이 빌드하고 TLS 변수를 준다:

```bash
# Fleet — gRPC 는 mTLS, WebSocket 은 서버 TLS 만
JWT_SECRET=<32자 이상> WORLD_IR_PATH=deploy/examples/demo-world.ir.json \
PROBE_TLS_CERT=deploy/certs/server.crt PROBE_TLS_KEY=deploy/certs/server.key \
PROBE_TLS_CLIENT_CA=deploy/certs/ca.crt \
cargo run -p probe-fleet-server --features serve --bin fleet-serve

# Solution / order-sim — 자기 표면은 TLS, Fleet 에는 클라이언트 인증서를 제시
PROBE_TLS_CERT=deploy/certs/server.crt PROBE_TLS_KEY=deploy/certs/server.key \
PROBE_TLS_CA=deploy/certs/ca.crt \
PROBE_TLS_CLIENT_CERT=deploy/certs/solution-client.crt PROBE_TLS_CLIENT_KEY=deploy/certs/solution-client.key \
FLEET_GRPC_URL=https://127.0.0.1:21061 \
cargo run -p probe-solution-server --bin solution-serve
```

order-sim 은 같은 자리에 `order-client.crt` / `order-client.key` 를, 관제는
`fleet-client.crt` / `.key` 를, 에이전트는 `agent-client.crt` / `.key` 를 준다.

**클라이언트 인증서는 호출자 종류마다 따로다.** 사이트의 인증서는 모두 같은 CA 에서
나오므로(로봇 포함) CA 서명만으로는 「우리 쪽 누군가」까지만 안다. 그래서 발급기는
종류마다 역할을 적은 인증서(URI SAN `urn:probe:role:<종류>`)를 따로 내고, 각 표면은 제
종류만 받는다(ADR-041 Am.2 · 아래 표). 한 종류의 키가 새도 그 종류의 일만 할 수 있다 —
로봇 PC 의 에이전트 키로는 주문을 내거나 관제 짝 박동을 흉내 낼 수 없다. 역할이 없던 옛
발급분(공용 `client.crt`)은 모든 서비스 표면이 거절하니 `probe-cert-issue --reissue` 로
다시 발급한다. 자기 인증서가 제 역할을 적지 않았으면 각 프로세스가 기동 때 ERROR 로그로
알린다.

**로봇의 인증서도 로봇마다 따로다.** 관제의 conduit 브로커는 접속한 인증서의
Organization 을 읽어 그 로봇의 토픽(`/tenants/<로봇 id>/…`)만 열어 준다(ADR-053).
남의 토픽을 구독하거나 남의 상태를 발행하면 브로커가 그 연결을 끊고, 로봇 이름이
없는 서비스 인증서는 접속부터 거절된다. 로봇을 들일 때마다 그 로봇의 인증서를
발급한다 — 이미 CA 가 있는 폴더에 `--robot` 만 주면 다른 인증서는 건드리지 않는다.
보관해 둔 `ca.key` 를 그 폴더에 잠시 되돌려 놓고 발급한 뒤 다시 옮긴다. 키가 없으면
발급기는 아무것도 쓰지 않고 멈춘다(`ca.crt` 만 있는 폴더에 새 CA 를 만들면 그 CA 를
믿던 모든 기계가 끊긴다):

```bash
probe-cert-issue --out deploy/certs --robot <로봇 UUID>     # robot-<하이픈 없는 id>.crt / .key
```

로봇은 `PROBE_TLS_CA` 와 자기 `robot-<id>.crt` / `.key` 를 `PROBE_TLS_CLIENT_CERT` /
`PROBE_TLS_CLIENT_KEY` 로 받는다. 관제는 자기 브로커에 프로세스 안에서 붙으므로
브로커용 클라이언트 인증서가 필요 없다. 평문 빌드(`insecure-plaintext`)의 브로커는
아무도 가두지 않는다 — 개발 전용이다.

`JWT_SECRET` 은 **32바이트 이상**이어야 한다(짧으면 기동 거부). 기동 배너가
실제 스킴을 말한다 — `fleet gRPC on https://… | WebSocket on wss://…`.

### 서비스 표면 mTLS — agent · fleet-signal (F2, TASK-067)

Solution 은 세 표면을 연다: 브라우저가 붙는 **HTTP API**(8080, bearer 인증)와,
서비스가 붙는 **agent-reporting**(27420)·**fleet-signal**(27421)이다. 셋은 같은
서버 인증서·키를 쓰지만, 뒤 둘은 **클라이언트 인증서를 강제**해야 한다(호스트
상태를 원장에 쓰고 릴리즈를 내려받는 표면이라). 전역 `PROBE_TLS_CLIENT_CA` 하나로
켜면 HTTP API 까지 mTLS 가 되어 브라우저가 깨지므로, 서비스 표면만 **전용 CA**로
강제한다:

```bash
PROBE_TLS_AGENT_CLIENT_CA=deploy/certs/ca.crt   # agent(27420)·fleet-signal(27421) 만 클라 인증서 요구
```

TLS 로 띄우면서 이 값을 빼면, 주소가 루프백이 아닌 한 Solution 은 **기동을 거부한다**
(관제 gRPC · 에이전트와 같은 규칙 — 네트워크가 닿는 서비스 표면은 호출자를 안다).
루프백 주소에서만 서버 TLS 로 뜨고 경고를 낸다. `run-local-stack.ps1` 은 mTLS
기동(비-`-Plaintext`)에서 이 값을 자동으로 넣는다.

### 누가 어느 표면을 부르나 — 인증서로 가른다

같은 CA 의 인증서라도 표면마다 받는 호출자가 다르다. mTLS 연결에서 제시된 인증서로
판정하고, 아니면 `PERMISSION_DENIED` 로 거절한다(평문 개발 빌드는 판정할 인증서가 없다).

| 표면 | 받는 호출자 |
|------|-------------|
| 에이전트 제어(`AgentControlService` — 등록 · 설치 · 실행 · 시간 설정 …) | **Solution**(`solution-client.crt`). 승인 대기 중인 호스트도 마찬가지다. 상태를 읽기만 하는 호출은 열려 있다 |
| 관제 `FleetService`(21061 — 시작 · 동기화 · 정지) | **Solution**(`solution-client.crt`) |
| 관제 `OrderService`(21061 — 주문 · 취소) | **주문 출처**(`order-client.crt` — order-sim · 상위 시스템) |
| 관제 짝 박동(21063) · Solution fleet-signal · 증인(27421) | **관제**(`fleet-client.crt`) |
| Solution agent-reporting · release-delivery(27420) | **에이전트**(`agent-client.crt`) |
| 관제 번들 파일 | **로봇**(`robot-<id>.crt`)만 |

로봇 인증서 · 역할 없는 인증서 · 다른 종류의 인증서는 위 어느 서비스 표면에서도 거절된다.

### 로봇용 꾸러미 리스너 — 관제 (ADR-087)

로봇은 주행할 레이아웃을 관제의 이 리스너에서 받는다(`GET /files/v1/{kind}/{sha256}` · 계약 =
`interface_contract.md` §3.3.1). 콘솔 HTTP · WebSocket 과 따로 열리고, 아래 변수가 없으면 열리지 않는다.
열리지 않은 관제는 인계에 주소 없는 알림을 싣는다 — 로봇은 이미 들고 있는 레이아웃만 켤 수 있어, 다른
솔루션을 시작하거나 월드를 다시 그리면 새 레이아웃을 받지 못하고 할당에서 빠진다(`robot_layout_not_taken`).
**현장 관제에는 연다.**

| 변수 | 뜻 |
|------|-----|
| `CONDUIT_FILES_LISTEN` | 바인드 주소 `host:port`(예 `0.0.0.0:8443`). 없으면 리스너를 열지 않는다 |
| `CONDUIT_FILES_URL` | 로봇이 닿는 기본 주소(예 `https://fleet-a.site:8443`). 없으면 바인드 주소를 그대로 쓴다 · `0.0.0.0` · `::` 에 바인드하면 **필수** · 리스너의 스킴(TLS = `https`)과 다르면 기동 거절 |
| `PROBE_TLS_CERT` / `PROBE_TLS_KEY` | 관제의 다른 리스너와 같은 서버 신원 |
| `PROBE_TLS_CLIENT_CA` | **필수** — 로봇 인증서를 낸 사이트 CA(브로커와 같은 값). TLS 인데 없으면 관제가 기동을 거절한다 |

- **포트** — 고정 기본값은 없다(로컬 스택 = 8443). 새 리스너는 동적 포트 범위 아래(32768 미만 ·
  `dev_environment_guide.md` §4 「동적 포트 범위」)에 둔다.
- **인증서** — 로봇은 브로커에 쓰는 그 인증서(`PROBE_TLS_CA` + `robot-<id>.crt` / `.key`)로 받는다. 따로
  낼 것은 없다. 로봇은 관제의 서버 인증서를 **`CONDUIT_FILES_URL` 의 호스트 이름으로 검증**하므로 서버
  인증서를 낼 때 그 이름(또는 IP)을 `--host` 에 넣는다(위 §인증서 발급 — `--host` 없이 낸 인증서는
  `localhost` · `127.0.0.1` 만 이름 짓는다). 로봇을 이름 짓지 않는 인증서(서비스 · 역할 인증서)는 403,
  인증서 없음 · 다른 CA 는 TLS 단계에서 끊긴다.
- **방화벽** — 로봇 → 관제 호스트의 그 포트(TCP) 인바운드를 연다. 관제는 방화벽 규칙을 만들지 않는다 —
  설치 절차의 몫이다. 이중화 짝이면 두 관제 호스트에서 모두 열고 관제마다 자기 `CONDUIT_FILES_URL` 을
  준다. 대기 관제는 리스를 쥐기 전에는 리스너를 열지 않고, 로봇은 활성 관제의 알림에 실린 주소로 받는다.
- **확인** — 관제 기동 출력 `bundle files for robots on <주소>, fetched at <기본 주소> (CONDUIT_FILES_LISTEN)`
  · 로봇 로그 `fleet link: robot <id> received layout <해시> (<지도>)` · 받기 실패는
  `fleet link: fetching layout <해시>: …`(1 s 에서 두 배씩 30 s 간격으로 다시 시도한다).
- **교체 옵션** — 한 번에 받는 로봇 수 · 교체가 로봇을 기다리는 상한 = 콘솔 관제 설정 「레이아웃 교체」
  (`GET` / `PUT /config/layout-rollout` · 기본 8 대 · 120 s).

### 웹 클라이언트도 함께 옮겨야 한다 (#130)

서버만 TLS 로 올리면 콘솔은 **평문 주소를 계속 두드린다**. 개발 서버(vite)는
세 가지가 같이 바뀌어야 한다:

```bash
cd client
VITE_API_PROXY_TARGET=https://localhost:8080 \
VITE_FLEET_WS_URL=wss://127.0.0.1:8081/ws \
VITE_ORDER_SIM_URL=https://127.0.0.1:21071 \
NODE_EXTRA_CA_CERTS=<리포 절대경로>/deploy/certs/ca.crt \
npm run dev
```

- `VITE_API_PROXY_TARGET` 만 바꾸면 부족하다 — **`/api` 는 vite 의 dev proxy 가
  중계**하고, 그 중계는 node 프로세스가 하므로 **node 가 사설 CA 를 믿어야**
  한다. 그것이 `NODE_EXTRA_CA_CERTS` 이고, 상대 경로는 `client/` 기준으로
  풀리므로 **절대경로**로 준다.
- `VITE_FLEET_WS_URL` · `VITE_ORDER_SIM_URL` 은 브라우저가 **직접** 잡는
  주소라 프록시를 타지 않는다. 여기는 운영자 PC 가 `ca.crt` 를 신뢰해야 한다
  (설치 절차의 몫). 검증만 할 때는 인증서 오류를 무시하는 임시 프로필로 띄운다.
- 운영 배포에서는 콘솔이 정적 산출물(`client/dist`)로 나가므로 이 절차는
  개발용이다. 배포 형상이 정해지면(B10) 그 형상의 절차로 대체된다.

## 시간 동기화 — 솔루션이 책임진다 (ADR-080 · TASK-194)

솔루션 서버가 도는 호스트가 NTP 서버가 되고, 거느린 호스트는 모두 그 호스트를 따른다. 솔루션 호스트는
설정 `clock.source` 가 `ntp` 면 `clock.ntp_servers`(현장 NTP)를, `self` 면 자기 시계를 기준으로 삼는다.
에이전트가 OS 시간 서비스의 설정을 바꾸고, 보정(천천히 · 한 번에)은 그 서비스가 한다. 어느 호스트가
솔루션 호스트인지는 등록 때 에이전트가 알려 준다(ADR-047 Amendment 2).

**에이전트가 스스로 하는 것**

| OS | 하는 것 |
|---|---|
| Linux (chrony) | `/etc/chrony/conf.d/probe.conf` 를 쓴다(`PROBE_AGENT_CHRONY_CONF` 로 바꿀 수 있다). 기본 설정 파일의 `pool` · `server` · `peer` · `sourcedir` 줄은 `# disabled by probe-agent (ADR-080):` 표시와 함께 주석으로 바꾼다 — 기준은 하나다. `conf.d` 를 읽지 않는 Red Hat 계열에는 `include` 한 줄을 붙인다. 그 뒤 `chrony` · `chronyd` 를 다시 띄운다 |
| Windows (w32time) | 서비스를 자동 시작으로 바꾸고, Microsoft 고정밀 설정(폴링 64 초 · `UpdateInterval` 100 · `FrequencyCorrectRate` 2)을 넣는다. 솔루션 호스트는 NTP 서버 제공자를 켜고 방화벽 규칙 `Probe NTP (ADR-080)`(UDP 123 인바운드)을 연다. 따르는 호스트는 `/manualpeerlist:<솔루션 호스트>,0x8` 만 둔다 |

**설치하는 사람이 챙길 것**

- 에이전트는 시간 설정을 바꿀 권한으로 돈다: Linux = root(또는 `CAP_SYS_TIME` + 설정 파일 쓰기), Windows = LocalSystem 서비스.
- Linux 는 `chrony` 가 깔려 있어야 한다(없으면 역할을 거절하고 이유를 남긴다). Linux 솔루션 호스트의 방화벽(firewalld · ufw)은 에이전트가 건드리지 않는다 — UDP 123 인바운드를 연다.
- 솔루션 호스트의 에이전트는 **현장망 주소로** 등록한다(스캔으로). 루프백으로만 알려지면 다른 호스트가 따를 수 없어 역할을 보내지 않고 이유를 남긴다.
- 도메인에 가입해 그룹 정책이 시간을 관리하는 Windows 호스트는 `PUT /host-clocks/{id}/management { "mode": "site_it" }` 로 넘긴다 — 설정을 건드리지 않고 재기만 한다.

**확인** — `GET /api/v1/host-clocks`(호스트별 오차 · 수준 · 시간 서비스가 동기화됐는가 · 역할을 못 받은 이유) · `POST /api/v1/host-clocks/sync { "instance_ids": [] }`(전체 동기화 · 관리자) · `GET /api/v1/host-clocks/sync/latest`. 실제 서비스 위 드릴(시계를 ±1 시간 뛰게 해도 대기 · 기한 · 리스 · 보존이 흔들리지 않는가)은 TASK-194 T4.

## 리눅스 호스트의 에이전트 — systemd 유닛 (ADR-048 Am.7)

유닛 파일 = [`agent/probe-agent.service`](agent/probe-agent.service). 바이너리는 `/usr/local/bin/agent-serve`, 데이터는
`/var/lib/probe/agent`, 현장 값(TLS · Solution 주소 · 서명 키)은 `/etc/probe/agent.env` 에 둔다(유닛의 기본값을 덮는다).

```bash
install -m 0755 agent-serve /usr/local/bin/agent-serve
install -m 0644 deploy/agent/probe-agent.service /etc/systemd/system/
systemctl daemon-reload && systemctl enable --now probe-agent
```

유닛의 네 줄은 지우거나 바꾸지 않는다 — 셋은 메모리가 바닥났을 때 주행 서버와 에이전트를 남기고, 하나는 에이전트를 멈추거나 다시
띄울 때 주행 서버를 남긴다.

| 줄 | 없으면 |
|---|---|
| `KillMode=process` | 에이전트 업데이트 · 크래시 · 재시작마다 주행 서버가 함께 죽는다(기본 `control-group`). `mixed` 는 SIGKILL 이라 주행 서버의 정지 순서를 건너뛴다 |
| `OOMPolicy=continue` | 커널이 부가 프로그램 하나를 정리하면 systemd 가 유닛 전체(에이전트 · 주행 서버)를 멈춘다(기본 `stop`) |
| `OOMScoreAdjust=-900` | 에이전트가 정리 후보가 된다(에이전트도 스스로 같은 값을 쓰지만 기동 전 틈이 있다) |
| `ManagedOOMPreference=omit` | `systemd-oomd` 를 켠 호스트에서 유닛 전체가 정리 후보가 된다 |

- 에이전트를 멈춰도(`systemctl stop probe-agent`) 그것이 띄운 프로그램은 남는다 — 다시 띄운 에이전트가 pid 로 다시 찾는다.
  호스트 종료 때는 남은 프로그램이 SIGTERM 을 받아 자기 정지 순서를 밟는다. 주행 서버까지 내리려면 콘솔에서 정지한다.
- **자동 시작 (ADR-048 Am.8)** — 에이전트는 원장(`managed.json`)의 프로그램마다 기록된 설정대로만 띄운다: 호스트가
  부팅하면 자동 시작이 켜진 것을 순서 오름차순으로(같은 번호는 함께 · 각자 지연 뒤 · 앞 번호가 준비되거나 1 분이 지나면 다음),
  같은 부팅 안에서 에이전트만 다시 뜨면 「에이전트 재시작 뒤 자동 시작」이 켜졌고 프로세스 목록에 없는 것만. 차례가 오면
  그때의 설정을 다시 읽는다(지연 중에 끈 프로그램은 띄우지 않는다). 이미 돌고 있는 프로그램은 다시 띄우지 않지만, 다음 번호는
  그것이 준비되기를 똑같이 기다린다.
  - 값은 Solution 이 패키지 공통값 + 설치본 덮어쓰기로 정해 보낸다 — 콘솔 = 소프트웨어 화면의 패키지 · 설치본 카드
    「자동 시작」(편집 = Administrator 이상) · API = `PUT /api/v1/sw-packages/{id}/autostart` ·
    `PUT /api/v1/sw-instances/{id}/autostart`. 보내기는 호스트마다 5 초 안에 끝나지 않으면 그만두고, 닿지 않은 에이전트는 다음
    보고 때 받는다(저장은 기다리지 않는다).
  - 부팅 식별은 OS 의 부팅 단위 값(리눅스 `boot_id` · macOS `kern.bootsessionuuid` · Windows 휘발성 레지스트리 키)이고,
    리눅스 · macOS 는 데이터 폴더에 `agent-<해시>.boot-id` 로 남는다. 그 기록을 읽지 못하면 새 부팅이 아니라 에이전트 재시작으로
    본다(사람이 멈춘 프로그램을 되살리지 않는 쪽). Windows 키는 서비스면 `HKLM`, 관리자가 아닌 실행이면 `HKCU` 의
    `SOFTWARE\Probe\Boot\agent-<해시>` — 두 곳 중 어디에 있어도 같은 부팅이다.
  - 드릴 = `deploy/drills/agent_autostart.sh`(root · 부팅 · 에이전트 재시작 둘 · 두 번째 부팅).
- 검증 드릴 = `deploy/drills/agent_unit.sh`(root · 실제 systemd · 600 MB 상한 · 유닛은 `/run` 에만 두고 끝나면 지운다).
  인자 셋째에 `oompolicy` · `killmode` 를 주면 그 줄을 뺀 유닛이 해당 확인에서 실패하는지 본다.

```bash
cargo build -p probe-agent-server --features serve,insecure-plaintext --bin agent-serve --example control_once
sudo bash deploy/drills/agent_unit.sh target/debug/agent-serve target/debug/examples/control_once
```

## Security scanning & SBOM (B29, ADR-040)

의존성 취약점 감시와 부품표 생성. **CI 와 로컬이 같은 스크립트를 실행한다** — 둘이 다른
일을 하면 한쪽이 몇 주 동안 거짓말을 해도 아무도 모른다(#128).

선행 조건 (1회):

```bash
cargo install --locked cargo-audit cargo-cyclonedx
cd client && npm ci        # @cyclonedx/cyclonedx-npm 이 devDependency 로 고정돼 있다
```

실행 (리포 루트):

```bash
cargo audit                       # .cargo/audit.toml 의 판정을 자동 적용
node deploy/audit-npm.mjs         # npm 판정 목록 적용
node deploy/audit-npm.mjs --raw   # 면제 없이 전량 — 새 권고를 분류할 때
node deploy/generate-sbom.mjs     # 부품표 → sbom/ (gitignore)
```

- **부품표는 커밋하지 않는다.** 정본은 CI(Linux)가 릴리즈마다 만드는 아티팩트다 —
  대상 플랫폼이 목록을 바꾸므로 개발자의 Windows 실행본은 확인용이다.
- **면제를 늘리려면 근거를 먼저 적는다** — `.cowork/04_implementation/vulnerability_management.md` §4
  에 무효화 조건·재검토 기한과 함께 올린 뒤 `.cargo/audit.toml` / `audit-npm.mjs` 를 고친다.
- 게이트는 비대칭이다: **스케줄 실행(매일 03:00 UTC)이 막고, PR·push 는 요약에만 적는다**
  (`.github/workflows/security.yml`).

## Execution tier (`docker-compose.execution.yml`)

Our own programs on Linux, as compose project `probe-execution-tier` next to the
data tier. The backup control server + agent and the drive server + agent join it
as services (TASK-193 R8, B43); today it holds the Linux toolchain.

| Service | Image | Role |
|---------|-------|------|
| `linux-build` | `probe-linux-build:1.96.0` ([`Dockerfile.linux-build`](./Dockerfile.linux-build)) | Builds Linux binaries and runs the Linux tests and real-time drills. Profile `tools` — `run` only, never `up` |

The source is mounted read-only; `target` and the cargo caches are tier volumes,
so every `run --rm` builds incrementally. `SYS_NICE` + unlimited `memlock` let the
realtime plan (ADR-078) apply SCHED_FIFO and `mlockall`; the kernel is Docker's
(WSL2 on Windows), so latency figures are not those of a PREEMPT_RT target.

```bash
# from the repo root
docker compose -f deploy/docker-compose.execution.yml run --rm linux-build \
  cargo test -p probe-runtime
# absolute-deadline and SCHED_FIFO drills (#[ignore])
docker compose -f deploy/docker-compose.execution.yml run --rm linux-build \
  cargo test -p probe-runtime --lib -- --ignored --nocapture ticks_do_not_drift a_thread_takes_fifo
```

## Teardown

```bash
docker compose down          # keep volumes
docker compose down -v       # drop all data
```

## Migrating a volume created before #186 (timescale image → `postgres:16`)

Volumes initialised by the old `timescale/timescaledb` image carry
`shared_preload_libraries = 'timescaledb'` in `postgresql.conf` and the
`timescaledb` extension in `template1`, `probe_solution` and `probe_solution_test`.
`postgres:16` refuses to start on such a volume (`could not access file "timescaledb"`).
Either drop the volume (`docker compose down -v` — dev data is disposable) or, to keep
the data, run **while the old container is still up**:

```sh
for db in template1 probe_solution probe_solution_test; do
  docker exec probe-postgres psql -U probe -d "$db" -c 'DROP EXTENSION IF EXISTS timescaledb'
done
MSYS_NO_PATHCONV=1 docker exec probe-postgres sed -i \
  -e "s/^shared_preload_libraries = 'timescaledb'/shared_preload_libraries = ''/" \
  -e "s/^timescaledb\./#&/" /var/lib/postgresql/data/postgresql.conf
docker compose up -d postgres   # recreates the container on the new image
```

