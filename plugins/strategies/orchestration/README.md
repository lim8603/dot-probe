# orchestration/

In-tree implementations of Fleet orchestration policy Port traits (ADR-016 R3).

Crates live **directly here** — no per-Port folder — because the policy type is
already in the package-name prefix (`probe-scheduler-*`, `probe-router-*`,
`probe-traffic-*`), the same flat convention as `interfaces/`.

## Policy types (package prefix `probe-{slot}-{name}`)

| Prefix | Trait | Trait crate | Examples |
|--------|-------|-------------|----------|
| `probe-scheduler-*` | `SchedulerPort` | `ports/probe-scheduler` (planned) | greedy task allocation |
| `probe-router-*` | `RouterPort` | `ports/probe-router` (planned) | Fleet-level routing (A* on RouteGraph) |
| `probe-traffic-*` | `TrafficManagementPort` | `ports/probe-traffic` (planned) | basic traffic management, lane locks |

`probe-router-*` covers Fleet-level routing, distinct from Robot local
navigation under `strategies/navigations/`. Populated in MS-005.

See ADR-016 (R1–R4) for the full directory layout policy.
