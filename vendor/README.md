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
   serial number of the connection that left it. A connection the broker has no
   room for settles nothing. A client that takes over without a
   clean session also has its earlier will published, as MQTT 3.1.1 asks.
5. **Late word of a connection that is gone is not taken for another's**
   (`src/router/`, `src/link/`, `src/server/broker.rs`). The router reuses the
   number of a connection as soon as it is free. The word that a connection had
   ended could then end the next one, a healthy robot's; and a slow client that
   asked for more after it was gone stopped the router with a panic, and with it
   every robot's traffic. Such word now carries the connection's serial number,
   which is never reused, and is dropped when it no longer matches.
6. **A bound on clients that are still connecting** (`src/server/broker.rs`).
   With handshakes on tasks of their own (3), a crowd of silent clients could take
   every file descriptor. At most `MAX_CONNECTING` are attended to at once, and the
   next wait in the listener's queue until one is through or given up. When the
   system refuses a socket, the listener rests before it tries again: it used to
   spin, with the thread that serves every robot.

7. **TLS on rustls 0.23, with ring** (`Cargo.toml`, `src/server/tls.rs`,
   `src/link/bridge.rs`). As published it verifies clients with rustls 0.22 and
   rustls-webpki 0.102, which get no more fixes. Its direct use of rustls-webpki,
   an error nothing raised, is gone.

The workspace builds it without its `websocket` feature, whose dependency lets a
client overflow the stack (RUSTSEC-2026-0694).

`Cargo.toml` also turns off the lints this source fails: cargo hides the warnings
of a crate from crates.io, and not those of one built from a path.

### Known and left as published

- A client that ends a persistent session as the last of a shared subscription's
  group, with messages unacknowledged, stops the router with a panic
  (`handle_disconnection` in `src/router/routing.rs`). Nothing here uses shared
  subscriptions.
- MQTT 5 only: a delayed will whose session ends with its connection is dropped,
  not published, when the client connects anew within the delay and without a
  clean start. And of two connections of one client that come in at once, the
  earlier may note itself last: the later one's delayed will is then published
  without its delay.
- A local link that asks for a device shadow (`LinkTx::shadow`) and ends at once
  stops the router with a panic. Nothing here asks for shadows.
- The server certificate, its key and the CA are read from disk for every TLS
  handshake. That costs little (100 robots connect at once in under a second), and
  a certificate reissued in place is presented from the next handshake on.
