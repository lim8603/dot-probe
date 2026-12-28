# Probe (`dot-probe`) — Unified Robotics Operations

> **One architecture. Different robots. Shared operations.**

Probe is a simulation-first robotics framework built in Rust to bring different
types of robots and automated equipment together under one operational system.

It spans site modeling, task orchestration, traffic coordination, resource
management, and operational monitoring — providing a common foundation for
running multiple robotic systems together. The same core control and safety
logic works with both simulated and physical devices, making it possible to
develop and test complex multi-robot scenarios in simulation before deploying
them in the real world.

**Status:** Public pre-release (`v0.1.0`) · Active development · Simulation-first · Open source (`MIT` / `Apache-2.0`)

![The live map of a battery plant: robots drive along links between workstations, junctions turn orange when reserved and blue when a robot is in them, and robots with an alarm are ringed in amber](docs/images/fleet.gif)

<sub>A generated battery plant with 50 virtual robots, half a minute at three times the speed.</sub>

> **Pre-release (0.1.0).** Probe is open source and under active development,
> and is not meant to run a real site yet. It carries no safety certification,
> its APIs and data formats may change without notice, and its defaults are for
> development only. See [Known limitations](#known-limitations) before running
> it anywhere other people or machines can reach.

## What it does

- **Site modeling and validation.** Draw a site layout over a CAD background,
  place equipment, docks, and chargers, and define robot models and job
  templates. Automated promotion checks have to pass before a layout goes live.
- **Task orchestration and resource management.** Take orders from an upstream
  system, break them into missions, and assign robots, chargers, and equipment.
  Orders are stored in a ledger so a restarted fleet server resumes work already
  under way.
- **Traffic coordination.** Coordinate multiple robots — including Probe's own
  and VDA 5050 robots — across a map of nodes, links, and junctions to keep them
  out of each other's way.
- **Operational monitoring and rewind.** Follow live robots, orders, and alarms
  on the web console map, and rewind past operations on the same map to inspect
  what happened.
- **Simulation-first execution.** Virtual robots run the same control and safety
  code as the robot server against virtual devices, and connect to the fleet
  over the same MQTT link as physical robots.
- **Fleet software updates.** Deliver signed packages through an agent on each
  host that verifies signatures before installation and rolls back automatically
  if health checks fail.

| ![The live map following one robot, turned so that the robot drives up the screen: its planned route and the junctions ahead, with its destination, speed, battery and load along the bottom](docs/images/follow.png) | ![The same map rewound by three minutes, framed in orange and marked as not real-time, with the events up to that moment beside it](docs/images/rewind.png) |
|---|---|
| **Following a robot.** The map turns with it, so the way ahead is up. | **Rewind.** The same map as it was three minutes ago. |
| ![The layout editor: nodes, one-way links, junctions and docks around the equipment, and the position and ports of the buffer rack picked](docs/images/layout-editor.png) | ![The list of checks a site was promoted on, each marked as passed or not run, with what it looked at](docs/images/promotion-checks.png) |
| **Layout editor.** Nodes, links, junctions and docks. | **Promotion checks.** What has to hold before a layout goes live. |

## How it fits together

Simulated and physical components share the same server contracts and core
logic, so scenarios built in simulation run against the same operational stack:

```mermaid
flowchart TB
  console["Console (client)"] -->|REST| solution["Solution server<br/>layouts, models, users, releases"]
  console -->|WebSocket| fleet["Fleet server<br/>orders, missions, traffic, alarms"]
  solution <-->|gRPC| fleet
  host["Upstream system<br/>or order-sim"] -->|gRPC| fleet
  robots["Robot servers<br/>or robot-sim"] -->|MQTT| fleet
  vda["VDA 5050 robots<br/>or vda-robot"] -->|MQTT| fleet
  agent["Agent, one per host"] <-->|gRPC| solution
```

## Quick start

One command builds everything and runs a generated battery plant with 50 virtual
robots on your machine. Tried on Windows 11, Ubuntu 24.04 and 26.04.

You need [Rust](https://rustup.rs), `protoc`, Node.js 24 or later, Python 3.11 or
later, and Docker running.

```bash
git clone https://github.com/lim8603/dot-probe.git
cd dot-probe
python deploy/demo.py      # python3 on Linux
```

When it says `ready`, open <http://127.0.0.1:5173> and sign in as `admin` /
`admin`. The robots stand still at first: the first orders go out within a minute.

```bash
python deploy/demo.py --site BATT-100   # a larger site: 50, 100, 200 or 300 robots
python deploy/demo.py --stop
```

Each start is a new run and forgets the one before it. For the development stack,
with TLS and drills, see [deploy/README.md](deploy/README.md).

## Known limitations

- **Not a safety function.** Probe plans and coordinates; it does not stop a
  robot from hitting a person or an object. That is the robot's own safety
  scanner and safety controller, which must stay in place and certified on
  their own.
- **Development accounts.** A fresh Solution server seeds `admin`/`admin` and
  `developer`/`developer` unless `BOOTSTRAP_ADMIN_*` and
  `BOOTSTRAP_DEVELOPER_*` say otherwise. Change them before anyone else can
  reach the server.
- **Development settings.** `deploy/.env.example` and `deploy/run-local-stack.ps1`
  hold or generate development passwords, tokens and keys. Do not reuse them.
- **No login throttling yet.** Failed sign-ins are not rate limited, so keep
  the servers off untrusted networks.
- **Sign-up tells which usernames are taken.** Anyone who reaches the Solution
  server can ask for an account, and is told when the name is in use.
- **No stable API.** REST, gRPC and message formats may change in any 0.x
  release.

To report a security problem, see [SECURITY.md](SECURITY.md).

## Robot integration

Probe separates fleet operations from robot-specific links through adapter
ports (`ports/`), so different robots can share the same map, traffic rules,
and console:

- **Native robots (`conduit`).** Probe's own robot server (and `robot-sim`)
  speaks a Protocol Buffers protocol over mTLS MQTT on the fleet's embedded
  broker. It supports full fleet integration: layout bundle sync, piece-by-piece
  route release, curved links and speed caps, direct fleet emergency stop and
  release, and PIO signal handshakes with equipment ports, chargers, and doors.
- **Third-party robots (VDA 5050 3.0.1).** The fleet server also accepts robots
  speaking VDA 5050 3.0.1 over the same embedded MQTT broker
  (`/tenants/{robot id}/vda5050/{topic}`, per-robot client certificates),
  running side by side with native robots. So far this has been tested against
  simulated VDA 5050 robots only, and equipment-signaling ports/chargers/doors
  are not assigned over VDA 5050.

<details>
<summary>VDA 5050 3.0.1 adapter coverage (details)</summary>

| Item | VDA 5050 | Probe's VDA 5050 adapter |
|---|---|---|
| Orders released piece by piece (base and horizon) | Yes | Yes |
| Curved edges (`trajectory`) | Yes | Yes, for a robot whose factsheet lists it |
| `pick`, `drop`, `startCharging`, `stopCharging` | Yes | Yes |
| `cancelOrder`, `startPause`, `stopPause`, `initializePosition` | Yes | Yes |
| State, errors, battery, safety state, connection, factsheet | Yes | Yes, shown and raised as alarms |
| Map check (the robot must have the fleet's map enabled) | Yes | Yes |
| Emergency stop from the fleet | No such command | Asks for a pause and raises an alarm (native conduit robots handle fleet e-stop directly) |
| Ports, chargers and doors where the robot exchanges signals with equipment | Not defined | Not assigned over VDA 5050 (supported on Probe's native conduit robots) |
| Zones (`zoneSet`, `responses`), corridors, map download, certificate update | Yes | Not yet |
| `visualization` | Yes | Not read |
| How often a robot sends its state | On events, at least every 30 s | Needs one within 10 s: a robot slower than that gets no work |

</details>

## Repository

| Folder | Holds |
|---|---|
| `servers/` | The programs: `solution`, `fleet`, `robot`, `agent`, and the simulators `robot-sim`, `order-sim` and `vda-robot` |
| `client/` | The web console (React, TypeScript) |
| `core/` | What the servers share: world model, events, clock, motion, alarms, TLS |
| `ports/` | The contracts a plugin implements |
| `plugins/` | Implementations: robot links, devices, planning and traffic strategies |
| `proto/` | gRPC and MQTT message definitions |
| `data/` | Reference sites of 50 to 300 robots, and the facts they are built from |
| `deploy/` | Local stack, containers and drills |
| `docs/` | Safety, security, hardware and policy documents, mostly in Korean |
| `.cowork/` | Design decisions, plans and reviews, in Korean |

## How it's built & Plans

Probe is developed alongside multiple AI coding agents, with a focus on system
architecture and core development. Requirements, design decisions, and project
context are kept consistent across sessions using the open-source
[`dot-cowork`](https://github.com/lim8603/dot-cowork) framework inside
[`.cowork/`](.cowork/).

`.cowork/` holds how Probe is designed and built, work not started included.
Plans there may change or be dropped, and are not a promise. Development started
in March 2026.

## Contributing

Probe is developed by one person for now and does not take outside pull requests
yet. Bugs and design questions are welcome as issues; see
[CONTRIBUTING.md](CONTRIBUTING.md). Security problems go through
[SECURITY.md](SECURITY.md).

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

Copyright (C) 2026 LIM SEUNG HYUN. Third-party attributions are in
[NOTICE](NOTICE).
