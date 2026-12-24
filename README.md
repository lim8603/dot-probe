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
