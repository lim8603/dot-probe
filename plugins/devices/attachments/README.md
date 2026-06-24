# attachments/

In-tree implementations of Robot attachment (actuator) Port traits (ADR-016 R3).

Crates live **directly here** — no per-sub-type folder — because the attachment
sub-type is already in the package-name prefix
(`probe-attachment-{lift,conveyor,gripper,manipulator}-*`), the same flat
convention as `interfaces/`.

## Sub-types (package prefix `probe-attachment-{type}-{impl}`)

| Prefix | Trait | Trait crate | Examples |
|--------|-------|-------------|----------|
| `probe-attachment-conveyor-*` | `ConveyorPort` | `ports/probe-attachment` | relay-IO conveyor, vendor PLC |
| `probe-attachment-lift-*` | `LiftPort` | `ports/probe-attachment` | `-hydraulic` (valve), `-virtual` (sim) |
| `probe-attachment-gripper-*` | `GripperPort` | `ports/probe-attachment` | pneumatic, electric |
| `probe-attachment-manipulator-*` | `ManipulatorPort` | `ports/probe-attachment` | UR SDK, Doosan SDK |

Direct-control attachments run under a sub-`ControlRuntime<AttachmentProfile>`
(ADR-006 §3, TASK-085); command-control attachments delegate motion to the
attachment's own controller.

See ADR-016 (R1–R4) for the full directory layout policy.
