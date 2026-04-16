# attachments/

In-tree builtin implementations of Robot attachment (actuator) Port traits (ADR-013).

## Slots (planned — populated in MS-010)

| Slot | Trait | Trait crate (planned) | Examples |
|------|-------|----------------------|----------|
| `conveyors/` | `ConveyorPort` | `core/probe-port-conveyor/` | relay-IO conveyor, vendor PLC |
| `lifts/` | `LiftPort` | `core/probe-port-lift/` | hydraulic + proportional valve, motor + encoder |
| `manipulators/` | `ManipulatorPort` | `core/probe-port-manipulator/` | UR SDK, Doosan SDK |

Direct-control attachments use a sub-`ControlRuntime<T>` (ADR-006 §3); command-
control attachments delegate motion to the attachment's own controller.

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-conveyor-io-relay`,
`probe-lift-hydraulic`.

See ADR-013 for the full directory layout policy.
