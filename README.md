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

## License

Probe is dual-licensed.

- **[GNU Affero General Public License v3.0 or later](LICENSE)** — free to use,
  including commercially. In return, distributing it or running a modified
  version that users reach over a network requires offering them the
  Corresponding Source (AGPL §13).
- **[Commercial license](COMMERCIAL-LICENSE.md)** — waives that
  source-disclosure obligation. Contact the copyright holder.

The AGPL does not require permission for commercial use; what the commercial
license sells is the waiver, not the permission.

Copyright (C) 2026 LIM SEUNG HYUN. Third-party attributions are in
[NOTICE](NOTICE).
