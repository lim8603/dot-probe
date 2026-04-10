# externals/

In-tree builtin implementations of Fleet upstream-system Port traits (ADR-013).

For mid-size customers without an existing MCS/WMS, Probe ships builtin
"all-in-one" implementations that the Fleet server can use as a substitute.
For enterprise customers, the same Port traits accept REST/gRPC adapters that
talk to the customer's actual MCS/WMS.

## Slots (planned — populated in MS-011)

| Slot | Trait | Trait crate (planned) | Examples |
|------|-------|----------------------|----------|
| `mcs/` | `McsPort` | `core/probe-port-mcs/` | builtin-simple, REST adapter |
| `wms/` | `WmsPort` | `core/probe-port-wms/` | builtin-simple, REST adapter |

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-mcs-builtin-simple`,
`probe-wms-rest-external`.

See ADR-013 for the full directory layout policy.
