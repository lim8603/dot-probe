# builtins/

Builtin simplified server implementations for customers without existing
upper-level systems (MES/MCS/WMS).

These are **actual lightweight servers**, not communication adapters.
Communication with the Fleet server is handled through `HostInterfacePort`
(defined in `interfaces/host-interfaces/`).

## Slots (planned — populated in MS-011)

| Slot | Description | Examples |
|------|-------------|----------|
| `mcs/` | Builtin simple MCS (order queue, priority, facility calls) | `probe-mcs-builtin-simple` |
| `wms/` | Builtin simple WMS (inventory location, in/out orders) | `probe-wms-builtin-simple` |

Enterprise customers with their own MCS/WMS do not use builtins — they
connect through `HostInterfacePort` adapters directly.

## Naming pattern

`probe-{slot}-builtin-{name}` — for example, `probe-mcs-builtin-simple`.

See ADR-013 for the full directory layout policy.
