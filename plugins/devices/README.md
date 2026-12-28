# devices/

Drivers of the devices a robot is built of. Their contracts are in
[`ports/probe-device`](../../ports/probe-device), those of the attachments in
[`ports/probe-attachment`](../../ports/probe-attachment).

Every driver here is virtual, for simulation and tests, except `probe-device-gamepad`.
No driver for a real scanner, drive or battery exists yet.

One folder per kind of device; `iomaps/`, `mcus/` and `visions/` are empty.
