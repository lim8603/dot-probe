# orchestration/

What the fleet server decides by. The contracts are the three modules of
[`ports/probe-orchestration`](../../../ports/probe-orchestration).

| Crate | Contract | Decides |
|---|---|---|
| `probe-scheduler-greedy` | `SchedulerPort` | Which robot gets a task |
| `probe-router-astar` | `PlannerPort` | The route over the site's nodes and links |
| `probe-traffic-basic` | `TrafficPort` | Which robot may enter a zone |

How a robot drives between two nodes is its own matter: see `../navigations/`.
