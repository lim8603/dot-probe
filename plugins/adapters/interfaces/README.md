# interfaces/

How the fleet server talks to robots. Each crate implements `FleetInterfacePort` of
[`ports/probe-fleet-interface`](../../../ports/probe-fleet-interface): commands go down,
state and events come up.

| Crate | Robots it reaches |
|---|---|
| `probe-fleet-interface-conduit` | Probe's own robot server, over MQTT with protobuf messages |
| `probe-fleet-interface-vda5050` | Robots that speak VDA 5050 3.0.1, over MQTT with JSON messages |
| `probe-fleet-interface-stub` | None: a double for contract tests |

Both MQTT links run on the broker the fleet server embeds, so a site installs none.
