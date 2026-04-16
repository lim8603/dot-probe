# orchestration/

In-tree builtin implementations of Fleet orchestration policy Port traits (ADR-013).

## Slots (planned — populated in MS-005)

| Slot | Trait | Trait crate (planned) | Examples |
|------|-------|----------------------|----------|
| `schedulers/` | `SchedulerPort` | `core/probe-port-scheduler/` | greedy task allocation |
| `fleet-planners/` | `PathPlanningPort` (Fleet) | `core/probe-port-fleet-planner/` | Fleet-level routing (A* on RouteGraph) |
| `traffics/` | `TrafficManagementPort` | `core/probe-port-traffic/` | basic traffic management, lane locks |

The `fleet-planners/` slot covers Fleet-level routing, distinct from Robot
local navigation under `algorithms/navigations/`.

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-scheduler-greedy`,
`probe-traffic-default`, `probe-fleet-planner-astar`.

See ADR-013 for the full directory layout policy.
