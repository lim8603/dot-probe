# services/

In-tree builtin implementations of `ServicePort` (ADR-013, ADR-006 §1.5).

This is a **category=slot** category: a single Port trait, so implementation
crates live directly under `services/` (step 2 exception).

## Trait crate (planned — populated in MS-011)

`core/probe-port-service/` — `ServicePort` trait for exposing data/APIs to
external systems.

## Planned implementations

The robot/fleet *exposes* data via `ServicePort` (opposite direction from
`interfaces/` which receives commands):

- `probe-service-opcua` — OPC UA exposure for MES/SCADA integration
- `probe-service-mqtt-pub` — MQTT publisher
- `probe-service-rest` — generic REST API
- `probe-service-custom-{customer}` — customer-specific protocols

## Naming pattern

`probe-service-{name}` — flat, no nested slot folder.

See ADR-013 for the full directory layout policy.
