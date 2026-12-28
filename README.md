# Probe

Fleet control for mobile robots in factories, written in Rust: a fleet server, a
site editor with a web console, the robot's own control server, and simulators
to try all of it without a robot.

![The live map of a battery plant: robots drive along links between workstations, junctions turn orange when reserved and blue when a robot is in them, and robots with an alarm are ringed in amber](docs/images/fleet.gif)

<sub>A generated battery plant with 50 virtual robots, half a minute at three times the speed.</sub>

> **Pre-release (0.1.0).** Probe is under active development and is not meant
> to run a real site. It carries no safety certification, its APIs and data
> formats may change without notice, and its defaults are for development
> only. See [Known limitations](#known-limitations) before running it anywhere
> other people or machines can reach.

## What it does

- **Runs a fleet.** Takes orders from the system above, turns them into
  missions, picks a robot for each, and keeps the robots out of each other's way
  on a map of nodes and links. Orders are kept in a ledger, so a restarted fleet
  server goes on with those under way.
- **Prepares a site.** Draw the layout over a CAD background, place equipment and
  chargers, and define robot models and jobs. A set of checks has to pass before
  a layout goes live.
- **Shows what happens, and what happened.** A live map with robots, orders and
  alarms, and a rewind on the same map.
- **Simulates first.** A virtual robot runs the robot server's own control and
  safety code on virtual devices, and reaches the fleet over the same MQTT link
  as a real one.
- **Updates software.** Signed packages, installed by an agent on each host that
  checks the signature again and rolls back when a health check fails.

| ![The live map following one robot, turned so that the robot drives up the screen: its planned route and the junctions ahead, with its destination, speed, battery and load along the bottom](docs/images/follow.png) | ![The same map rewound by three minutes, framed in orange and marked as not real-time, with the events up to that moment beside it](docs/images/rewind.png) |
|---|---|
| **Following a robot.** The map turns with it, so the way ahead is up. | **Rewind.** The same map as it was three minutes ago. |
| ![The layout editor: nodes, one-way links, junctions and docks around the equipment, and the position and ports of the buffer rack picked](docs/images/layout-editor.png) | ![The list of checks a site was promoted on, each marked as passed or not run, with what it looked at](docs/images/promotion-checks.png) |
| **Layout editor.** Nodes, links, junctions and docks. | **Promotion checks.** What has to hold before a layout goes live. |

## How it fits together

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

## Robots of other makers (VDA 5050)

The fleet server takes robots that speak VDA 5050 3.0.1 over its embedded MQTT
broker, beside Probe's own. So far this has run against simulated robots only,
never against a real one.

| Item | VDA 5050 | Probe |
|---|---|---|
| Orders released piece by piece (base and horizon) | Yes | Yes |
| Curved edges (`trajectory`) | Yes | Yes, for a robot whose factsheet lists it |
| `pick`, `drop`, `startCharging`, `stopCharging` | Yes | Yes |
| `cancelOrder`, `startPause`, `stopPause` | Yes | Yes |
| State, errors, battery, safety state, connection, factsheet | Yes | Yes, shown and raised as alarms |
| Map check (the robot must have the fleet's map enabled) | Yes | Yes |
| Emergency stop from the fleet | No such command | Asks for a pause and says so |
| Ports, chargers and doors where the robot exchanges signals with equipment | Not defined | No: the robot gets no such work |
| Zones (`zoneSet`, `responses`), corridors, map download, certificate update | Yes | Not yet |
| `visualization` | Yes | Not read |
| How often a robot sends its state | On events, at least every 30 s | Needs one within 10 s: a robot slower than that gets no work |

Topics are `/tenants/{robot id}/vda5050/{topic}`, and a robot signs in with its own
client certificate.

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

## Plans

`.cowork/` holds how Probe is designed and built, work not started included. Plans
there may change or be dropped, and are not a promise. Development started in
March 2026.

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
