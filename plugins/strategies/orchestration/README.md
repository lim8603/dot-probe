# orchestration/

In-tree implementations of Fleet orchestration policy Port traits (ADR-016 R3).

Crates live **directly here** — no per-Port folder — because the policy type is
already in the package-name prefix (`probe-scheduler-*`, `probe-router-*`,
`probe-traffic-*`), the same flat convention as `interfaces/`.

## Policy types (package prefix `probe-{slot}-{name}`)

All three Port traits live in a **single** trait crate `ports/probe-orchestration`
(TASK-045, ADR-016 R4 — one crate, three trait modules; not three separate port
crates).

| Prefix | Trait | Examples |
|--------|-------|----------|
| `probe-scheduler-*` | `SchedulerPort` | `probe-scheduler-greedy` (greedy task allocation, TASK-046) |
| `probe-router-*` | `PlannerPort` | Fleet-level routing (A* on route graph, TASK-047) |
| `probe-traffic-*` | `TrafficPort` | basic traffic management, lane locks (TASK-048) |

`probe-router-*` covers Fleet-level routing (implements `PlannerPort`), distinct
from Robot local navigation under `strategies/navigations/`. Populated in MS-005.

See ADR-016 (R1–R4) for the full directory layout policy.
