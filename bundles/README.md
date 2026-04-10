# bundles/

Build/deploy units for Probe (ADR-014).

A **bundle** is a small cargo crate that bundles a `ControlProfile`
implementation, the Cargo dependencies for the plugins it needs, and a
default config. It is the unit that a robot server or fleet server binary
imports.

## Bundle types

| Bundle type | Naming | Purpose |
|-------------|--------|---------|
| Robot bundle | `robot-bundle-{model}` | One robot model's plugin set (kinematics + scanner + imu + bms + localization + navigation + perception + ...) |
| Fleet bundle | `fleet-bundle-{deployment}` | Fleet-side plugin set (scheduler + traffic + mcs + wms + facilities + ...) + dependencies on the robot bundles operated in this deployment |

## Heterogeneous fleet operation

Fleet is an *operation* unit, not a container. A single fleet typically
operates multiple robot models simultaneously:

```
fleet-bundle-warehouse-default
  ├── (Fleet plugin: scheduler-greedy, traffic-default, mcs-builtin, ...)
  ├── robot-bundle-doublesteer-warehouse-v1   (3 instances)
  ├── robot-bundle-pallet-jack-v2             (5 instances)
  └── robot-bundle-quadruped-inspector        (1 instance)
```

The fleet bundle's `Cargo.toml` declares dependencies on each robot bundle it
operates, so the fleet server binary has all `ControlProfile`s available at
runtime. New robot model = new `robot-bundle-*` crate added to the fleet
bundle's deps.

## ControlProfile trait

Each bundle's `src/lib.rs` implements `ControlProfile` (defined in
`core/probe-port-control-profile/`). The trait is the type-level contract
between bundles and `ControlRuntime<T>` (ADR-006 §3).

## When are bundles populated?

Per ADR-014's incremental migration policy:

- **MS-005 entry**: first `fleet-bundle-*` (with orchestration plugins)
- **MS-009 entry**: first `robot-bundle-*` (with kinematics/* slots)
- **MS-010 / MS-011**: dependency matrix grows as more device/external plugins are added

This directory is empty until then. See ADR-014 for the full bundle
architecture and ADR-013 for the underlying plugin slot rule.
