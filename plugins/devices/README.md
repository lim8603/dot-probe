# devices/

In-tree builtin implementations of Robot device Port traits (ADR-013).

## Slots (planned — populated in MS-010)

| Slot | Trait | Trait crate (planned) | Examples |
|------|-------|----------------------|----------|
| `scanners/` | `ScannerPort` | `core/probe-port-scanner/` | R2000, SICK TiM, virtual |
| `imus/` | `ImuPort` | `core/probe-port-imu/` | Bosch BMI, vendor SDKs |
| `bms/` | `BmsPort` | `core/probe-port-bms/` | CAN, serial, ethernet |
| `visions/` | `VisionPort` | `core/probe-port-vision/` | RealSense (RJ45/PoE), depth cameras |
| `joysticks/` | `JoystickPort` | `core/probe-port-joystick/` | USB HID, serial joysticks |
| `iomaps/` | `IoMapPort` | `core/probe-port-iomap/` | Modbus, EtherCAT, Hilscher |
| `mcus/` | `MotorControlUnitPort` | `core/probe-port-mcu/` | CANOpen, vendor MCUs (TASK-111) |

## Naming pattern

`probe-{slot}-{name}` — for example, `probe-scanner-r2000`, `probe-bms-can-12s`.

`core/probe-device/` (the existing crate from TASK-034) will be decomposed
into the per-trait crates above when MS-010 begins (ADR-013, ADR-012).

See ADR-013 for the full directory layout policy.
