# probe
Probe is a simulation-first robotics operations framework.

Development started in March 2026.

> **Pre-release (0.1.0).** Probe is under active development and is not meant
> to run a real site. It carries no safety certification, its APIs and data
> formats may change without notice, and its defaults are for development
> only. See [Known limitations](#known-limitations) before running it anywhere
> other people or machines can reach.

## Known limitations

- **Not a safety function.** Probe plans and coordinates; it does not stop a
  robot from hitting a person or an object. That is the robot's own safety
  scanner and safety controller, which must stay in place and certified on
  their own.
- **Development accounts.** A fresh Solution server seeds `admin`/`admin` and
  `developer`/`developer` unless `BOOTSTRAP_ADMIN_*` and
  `BOOTSTRAP_DEVELOPER_*` say otherwise. Change them before anyone else can
  reach the server.
- **Development settings.** `deploy/.env.example` and `deploy/run-local-stack.ps1`
  hold or generate development passwords, tokens and keys. Do not reuse them.
- **No login throttling yet.** Failed sign-ins are not rate limited, so keep
  the servers off untrusted networks.
- **No stable API.** REST, gRPC and message formats may change in any 0.x
  release.

To report a security problem, see [SECURITY.md](SECURITY.md).

## Robots of other makers (VDA 5050)

The fleet server takes robots that speak VDA 5050 3.0.1 over its embedded MQTT
broker, beside Probe's own. So far this has run against simulated robots only,
never against a real one.

| VDA 5050 | In Probe |
|---|---|
| Orders, released piece by piece (base and horizon) | Yes |
| Curved edges (`trajectory`) | Yes, for a robot whose factsheet lists it |
| `pick`, `drop`, `startCharging`, `stopCharging` | Yes |
| `cancelOrder`, `startPause`, `stopPause` | Yes |
| State, errors, battery, safety state, connection, factsheet | Yes, shown and raised as alarms |
| Map check (the robot must have the fleet's map enabled) | Yes |
| Emergency stop from the fleet | No such command in the standard: the fleet asks for a pause and says so |
| Ports, chargers and doors where the robot exchanges signals with equipment | No: the robot gets no such work |
| Zones (`zoneSet`, `responses`), corridors, map download, certificate update | Not yet |
| `visualization` | Not read |
| Robots that leave 10 s or more between two states | No: they get no work |

Topics are `/tenants/{robot id}/vda5050/{topic}`, and a robot signs in with its own
client certificate.

## Plans

`.cowork/` holds how Probe is designed and built, work not started included. Plans
there may change or be dropped, and are not a promise.

## License

Licensed under either of

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT license](LICENSE-MIT)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

Copyright (C) 2026 LIM SEUNG HYUN. Third-party attributions are in
[NOTICE](NOTICE).
