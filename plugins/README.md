# algorithms/

In-tree builtin implementations of algorithm Port traits (ADR-013).

## Slots

| Slot | Trait | Trait crate | Status |
|------|-------|-------------|--------|
| `localizations/` | `LocalizationPort` | `core/probe-port-localization/` | Active |
| `navigations/` | `NavigationPort` | `core/probe-port-navigation/` | Active |
| `perceptions/` | `PerceptionPort` | `core/probe-port-perception/` | Active |

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-localization-reflector`,
`probe-navigation-hierarchical-mppi`, `probe-perception-traversal-grid`.

Multiple variants of the same algorithm family live side by side as separate
crates inside their slot folder. SemVer is tracked in each crate's
`Cargo.toml`, not in the folder name.

See ADR-013 (Plugin Architecture & Directory Layout) for the full policy.
