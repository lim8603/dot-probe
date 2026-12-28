# plugins/

Implementations of the contracts in [`ports/`](../ports), one crate each. A server picks
the ones it runs by its Cargo dependencies and its settings.

| Folder | Holds |
|---|---|
| `adapters/interfaces/` | How the fleet talks to robots: Probe's own link (`conduit`), VDA 5050, and a stub for tests |
| `adapters/eventstream/` | The fleet's event stream, on Redis |
| `adapters/maintenance/` | A robot's lifetime counters, in SQLite |
| `devices/` | What a robot is built of. All are virtual so far, but for the gamepad |
| `strategies/orchestration/` | Task allocation, routing and traffic |
| `strategies/localizations/`, `navigations/`, `perceptions/` | Algorithms a robot runs |

The folders that hold a README alone are places kept for what is planned.

A crate is named after what it implements: `probe-{contract}-{name}`, as in
`probe-localization-reflector` or `probe-device-bms-virtual`. See
[ADR-016](../.cowork/03_design_artifacts/adrs/ADR-016.md) for the layout (Korean).
