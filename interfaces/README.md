# interfaces/

In-tree builtin implementations of communication-interface Port traits (ADR-013).

This category covers all system-to-system and system-to-human communication
interfaces. The legacy top-level `adapters/` folder will be merged into this
category as those crates evolve.

## Slots (planned — populated in MS-011)

| Slot | Trait | Trait crate (planned) | Examples |
|------|-------|----------------------|----------|
| `fleet-interfaces/` | `FleetInterfacePort` | `core/probe-port-fleet-interface/` | VDA5050+MQTT, REST/WebSocket, custom protocols |
| `host-interfaces/` | `HostInterfacePort` | `core/probe-port-host-interface/` | REST/gRPC adapter to customer MES/MCS/WMS |
| `hmi-remotes/` | `HmiRemotePort` | `core/probe-port-hmi-remote/` | WebSocket UI for field engineers |
| `hmi-panels/` | `HmiPanelPort` | `core/probe-port-hmi-panel/` | physical panels, touch LCD, dummy |

`FleetInterfacePort` is the evolution of the existing `RobotAdapter` trait
(ADR-001) — bidirectional command/state/event channel between robot and
control system. Existing `adapters/probe-adapter-vda5050` and
`adapters/probe-adapter-sim` will migrate here as `FleetInterfacePort`
implementations.

`HostInterfacePort` handles communication between the Fleet server and
upper-level systems (MES/MCS/WMS). Customers without their own upper system
can use builtin servers from `builtins/` instead.

Priority rules between `FleetInterfacePort`, `HmiRemotePort`, and
E-Stop are defined in ADR-006 §1.4.

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-fleet-interface-vda5050`,
`probe-host-interface-rest`, `probe-hmi-panel-touch`.

See ADR-013 for the full directory layout policy.
