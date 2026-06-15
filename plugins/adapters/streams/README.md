# streams/

In-tree builtin implementations of video/CCTV stream Port traits (ADR-013).

Spans both Robot (publisher) and Fleet/Operator (consumer) sides.

## Slots (planned — populated in MS-011)

| Slot | Trait | Trait crate (planned) | Examples |
|------|-------|----------------------|----------|
| `videos/` | `VideoStreamPort` | `core/probe-port-video/` | RTSP endpoint, WebRTC on-demand |
| `cctvs/` | `CctvPort` | `core/probe-port-cctv/` | PTZ control via Modbus TCP servo (TASK-112) |

DVR/blackbox recording is intentionally separated: the robot exposes only an
RTSP endpoint, and external DVR systems (Frigate, ZoneMinder, etc.) handle
recording. Live view from the operator UI uses on-demand WebRTC streaming with
concurrent-viewer limits.

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-video-rtsp`, `probe-video-webrtc`,
`probe-cctv-ptz-modbus`.

See ADR-013 for the full directory layout policy.
