# vendor

Third-party source built from this repository instead of from crates.io, because
it carries fixes of our own. `Cargo.toml` swaps it in under `[patch.crates-io]`.
These crates are not workspace members: the workspace's lints and tests do not
cover them.

## rumqttd

| | |
|---|---|
| Version | 0.20.0, as published on crates.io |
| Checksum of the `.crate` file | `32399b9dee6e96350790223dd7356bf7f8f15009d7e58e20f4093f1137213e16` |
| Upstream commit | `c03ba8bbb785dc6cd7809ce14fc2845d14b6bb74` (`rumqttd/` in <https://github.com/bytebeamio/rumqtt>) |
| License | Apache-2.0 (`rumqttd/LICENSE`, from the upstream repository) |
| Left out | `Cargo.lock`, `Cargo.toml.orig`, `.gitignore` |
| Tests of our changes | `servers/fleet/tests/broker_faults.rs` |

`cargo audit` matches advisories to crates.io packages, so it no longer reports
one against rumqttd itself. Its dependencies are still checked.

### Changes

The commit that brought the source in holds it as published, so
`git log -- vendor/rumqttd` after it is every change. To move to a new version,
replace the source in a commit of its own and carry over what upstream has not
fixed by then. A modified file says so in its first line.

1. **A client cut off as it connects no longer locks everyone out**
   (`src/server/broker.rs`). When it dialled again, telling its previous
   connection about the takeover panicked if that one had already ended. The
   panic poisoned a lock every new connection takes, and the listener refused all
   of them until a restart. Upstream: issue #1062, pull request #1066 (open).
2. **A connection that breaks before its CONNACK is sent gives its place back**
   (`src/link/remote.rs`, `src/server/broker.rs`). It stayed registered, and
   `max_connections` of them filled the broker.
3. **A TLS or WebSocket handshake neither holds up the next client nor lasts
   for ever** (`src/server/broker.rs`). The accept loop waited for each handshake
   to end, so one client that went silent kept all others out. Each handshake now
   runs on its own task and gets `connection_timeout_ms`.
4. **A client that connects anew keeps its own will** (`src/router/`,
   `src/link/`, `src/server/broker.rs`). Wills were known by client id alone, so
   the end of the earlier connection published the new one's will and removed it:
   when the client really was lost later, nothing said so. The router now settles
   the earlier will as it takes the new connection in, and each will carries the
   number of the connection that left it. A client that takes over without a
   clean session also has its earlier will published, as MQTT 3.1.1 asks.

`Cargo.toml` also turns off the lints this source fails: cargo hides the warnings
of a crate from crates.io, and not those of one built from a path.
