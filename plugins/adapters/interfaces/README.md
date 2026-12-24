# interfaces/

In-tree implementations of communication-interface Port traits (ADR-016 R3).

This category holds all system-to-system and system-to-human communication
adapters. Crates live **directly here** — no per-Port sub-folder — because the
Port type is already in the package-name prefix (`probe-{slot}-{name}`), so a
`fleet-interfaces/` folder would just triple-encode "fleet interface". (Contrast
`devices/`, which keeps per-type folders because device packages are named by
model — `probe-device-r2000` — not by Port type.)

The legacy top-level `adapters/probe-fleet-interface-*` crates were merged here
(#064).

## Port types (package prefix `probe-{slot}-{name}`)

| Prefix | Trait | Trait crate | Status |
|--------|-------|-------------|--------|
| `probe-fleet-interface-*` | `FleetInterfacePort` | `ports/probe-fleet-interface` | **populated** — `-stub`, `-vda5050` |
| `probe-host-interface-*` | `HostInterfacePort` | `ports/probe-host-interface` (planned) | planned (MS-011) |
| `probe-hmi-remote-*` | `HmiRemotePort` | `ports/probe-hmi-remote` (planned) | planned (MS-011) |
| `probe-hmi-panel-*` | `HmiPanelPort` | `ports/probe-hmi-panel` (planned) | planned (MS-011) |

`FleetInterfacePort` (the trait formerly called `RobotAdapter`, ADR-001 —
renamed #061) is the bidirectional command/state/event channel between a robot
and the control system. `probe-fleet-interface-vda5050` (VDA 5050 messages and orders) and
`probe-fleet-interface-stub` (contract-test double, ADR-017 de-sim) implement it.

`HostInterfacePort` handles communication between the Fleet server and
upper-level systems (MES/MCS/WMS). Customers without their own upper system can
use builtin servers from `builtins/` instead.

Priority rules between `FleetInterfacePort`, `HmiRemotePort`, and E-Stop are
defined in ADR-006 §1.4.

See ADR-016 (R1–R4) for the full directory layout policy.
