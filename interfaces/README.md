# interfaces/

In-tree builtin implementations of communication-interface Port traits (ADR-013).

This category covers both directions of system-to-human and system-to-system
communication. The legacy top-level `adapters/` folder will be merged into this
category as those crates evolve.

## Slots (planned — populated in MS-011)

| Slot | Trait | Trait crate (planned) | Examples |
|------|-------|----------------------|----------|
| `fleet-interfaces/` | `FleetInterfacePort` | `core/probe-port-fleet-interface/` | VDA5050+MQTT, REST/WebSocket, custom protocols |
| `operator-interfaces/` | `OperatorInterfacePort` | `core/probe-port-operator-interface/` | WebSocket UI for field engineers |
| `operator-panels/` | `OperatorPanelPort` | `core/probe-port-operator-panel/` | physical panels, touch LCD, dummy |

`FleetInterfacePort` is the evolution of the existing `RobotAdapter` trait
(ADR-001) — bidirectional command/state/event channel between robot and
control system. Existing `adapters/probe-adapter-vda5050` and
`adapters/probe-adapter-sim` will migrate here as `FleetInterfacePort`
implementations.

Priority rules between `FleetInterfacePort`, `OperatorInterfacePort`, and
E-Stop are defined in ADR-006 §1.4.

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-fleet-interface-vda5050`,
`probe-operator-panel-touch`.

See ADR-013 for the full directory layout policy.
