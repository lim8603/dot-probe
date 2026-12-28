//! The virtual devices a robot model fits run their device cycles without the heap.
//!
//! A device thread connects, enters its real-time plan, and only then reads (ADR-078):
//! whatever a device needs it prepares when built or connected. Each test connects a
//! device and runs its very first cycles under the allocation guard, with the commands
//! its device thread sends, so a frame built lazily on the first read aborts the run.

use std::time::Duration;

use assert_no_alloc::assert_no_alloc;
use probe_device::bms::BmsPort;
use probe_device::brake::{BrakePort, RequestableBrakeState};
use probe_device::contactor::{ContactorId, ContactorPort, RequestableState};
use probe_device::protective_stop::ProtectiveStopPort;
use probe_device::{Connectable, DeviceDriver, OperatingSwitchPort, SwitchPosition};

const CYCLES: usize = 20;

fn connected<D: Connectable>(mut device: D) -> D {
    device.connect(Duration::ZERO).unwrap();
    device
}

#[test]
fn the_virtual_contactor_bank_cycles_without_the_heap_from_its_first_read() {
    let mut bank = connected(probe_device_contactor_virtual::VirtualContactorBank::new(
        "mc", 2,
    ));
    assert!(bank.latest_telemetry().is_none(), "nothing read yet");
    // A cut, its withdrawal (the precharge), and the charge contactor closing and
    // opening: every move the bank makes.
    let requests = [
        (ContactorId::Main, RequestableState::Open),
        (ContactorId::Main, RequestableState::Closed),
        (ContactorId::Charge, RequestableState::Closed),
        (ContactorId::Charge, RequestableState::Open),
    ];
    assert_no_alloc(|| {
        for (id, state) in requests {
            for _ in 0..CYCLES {
                bank.read().unwrap();
                bank.set_desired_state(id, state).unwrap();
                bank.write().unwrap();
            }
        }
    });
    assert_eq!(bank.latest_telemetry().unwrap().snapshots.len(), 3);
}

#[test]
fn the_virtual_brake_bank_cycles_without_the_heap() {
    let mut brake = connected(probe_device_brake_virtual::VirtualBrakeBank::new(
        "brake", 2, 2,
    ));
    assert_no_alloc(|| {
        for state in [
            RequestableBrakeState::Released,
            RequestableBrakeState::Engaged,
        ] {
            for _ in 0..CYCLES {
                brake.read().unwrap();
                for i in 0..brake.supported_ids().len() {
                    let id = brake.supported_ids()[i];
                    brake.set_desired_state(id, state).unwrap();
                }
                brake.write().unwrap();
            }
        }
    });
}

#[test]
fn the_virtual_battery_cycles_without_the_heap_from_its_first_read() {
    let mut battery = connected(probe_device_bms_virtual::VirtualBattery::new(
        "bms", 0.8, 0.001,
    ));
    assert!(battery.latest_telemetry().is_none(), "nothing read yet");
    assert_no_alloc(|| {
        for _ in 0..CYCLES {
            battery.read().unwrap();
            battery.write().unwrap();
        }
    });
    assert!(battery.latest_telemetry().is_some());
}

#[test]
fn the_virtual_indicator_cycles_without_the_heap() {
    use probe_device::{IndicatorMode, IndicatorPort};

    let mut lamp = connected(probe_device_indicator_virtual::VirtualIndicator::new(
        "lamp",
    ));
    assert_no_alloc(|| {
        for mode in [
            IndicatorMode::StartWarning,
            IndicatorMode::Active,
            IndicatorMode::Emergency,
        ] {
            for _ in 0..CYCLES {
                lamp.read().unwrap();
                lamp.set_mode(mode);
                lamp.write().unwrap();
            }
        }
    });
    assert_eq!(lamp.current_mode(), IndicatorMode::Emergency);
}

#[test]
fn the_virtual_safety_scanner_and_switch_cycle_without_the_heap() {
    let mut scanner =
        connected(probe_device_safety_scanner_virtual::VirtualSafetyScanner::new("scan", true));
    let mut switch = connected(
        probe_device_operating_switch_virtual::VirtualOperatingSwitch::new(
            "switch",
            SwitchPosition::Automatic,
        ),
    );
    assert_no_alloc(|| {
        for set in 0..CYCLES {
            scanner.read().unwrap();
            #[allow(clippy::cast_possible_truncation)]
            scanner.select_field_set(set as u8);
            scanner.write().unwrap();
            switch.read().unwrap();
            switch.write().unwrap();
        }
    });
    assert!(scanner.active_field_set().is_some());
    assert_eq!(switch.position(), Some(SwitchPosition::Automatic));
}

#[test]
fn the_virtual_pio_module_cycles_without_the_heap_from_its_first_read() {
    use probe_device::{PioAddress, PioCapability, PioLink, PioPeer, PioPort};
    use probe_device_pio_virtual::{PioResponse, VirtualPio};

    // Equipment that answers the robot's lines shifted up one, so every cycle runs
    // the responder on what was written.
    let echo = |_: &PioPeer, outputs: u8| PioResponse {
        inputs: outputs << 1,
        reachable: true,
    };
    let mut pio = connected(VirtualPio::new(
        "pio",
        PioCapability::IR | PioCapability::RF,
        2,
        echo,
    ));
    let a = PioPeer::rf(PioAddress::new(b"0123456789abcdef").unwrap()).unwrap();
    let b = PioPeer::rf(PioAddress::new(b"B").unwrap()).unwrap();
    assert!(pio.latest_sample().is_none(), "nothing read yet");
    // Pairing, the handshake's lines, a change of peer, infrared, and letting go.
    assert_no_alloc(|| {
        for peer in [Some(a), Some(b), Some(PioPeer::ir()), None] {
            for lines in 0..CYCLES {
                pio.read().unwrap();
                pio.select_peer(peer).unwrap();
                #[allow(clippy::cast_possible_truncation)]
                pio.set_outputs(lines as u8);
                pio.write().unwrap();
            }
        }
    });
    assert_eq!(pio.latest_sample().unwrap().link, PioLink::Disconnected);
}
