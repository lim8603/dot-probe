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

`cargo audit` matches advisories to crates.io packages, so it no longer reports
one against rumqttd itself. Its dependencies are still checked.
