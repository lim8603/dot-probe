# facilities/

In-tree builtin implementations of `FacilityPort` (ADR-013, ADR-006 §1.6).

This is a **category=slot** category: the category contains a single Port trait,
so implementation crates live directly under `facilities/` (step 2 exception).

## Trait crate (planned — populated in MS-011)

`core/probe-port-facility/` — `FacilityPort` trait + facility action types.

## Planned implementations

Fleet Orchestrator inserts facility actions into Task DAG when paths cross
external facilities:

- `probe-facility-door-modbus` — gate doors via Modbus PLC
- `probe-facility-elevator-{vendor}` — elevators (vendor-specific APIs)
- `probe-facility-charger-{vendor}` — charging stations
- `probe-facility-autogate-{vendor}` — automatic gates (relay/HTTP)

## Naming pattern

`probe-facility-{name}` — flat, no nested slot folder.

See ADR-013 for the full directory layout policy.
