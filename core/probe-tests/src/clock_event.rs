//! Integration: `SimClock` + `EventLog` time-ordered event pipeline.

use probe_clock::{DeterminismLevel, SimClock};
use probe_event::{EventEnvelope, EventLog, ProbeEvent, SimTime};

fn make_robot_event(sim_time_ms: u64, robot_id: &str) -> ProbeEvent {
    ProbeEvent::RobotStateUpdated {
        envelope: EventEnvelope::new(SimTime::from_ms(sim_time_ms), "adapter"),
        robot_id: robot_id.into(),
        state: serde_json::json!({"x": 10.0, "y": 20.0}),
    }
}

#[test]
fn clock_drives_event_log_monotonically() {
    let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 100);
    let mut log = EventLog::new();

    // Simulate 10 ticks, emitting one event per tick.
    for i in 0..10 {
        let t = clock.tick().unwrap();
        let event = ProbeEvent::RobotStateUpdated {
            envelope: EventEnvelope::new(SimTime::from_ms(t), "sim"),
            robot_id: format!("R-{i:02}"),
            state: serde_json::json!({"tick": i}),
        };
        log.append(event).unwrap();
    }

    assert_eq!(log.len(), 10);
    assert_eq!(log.last_sim_time(), SimTime::from_ms(1000));
    assert_eq!(clock.sim_time_ms(), 1000);
}

#[test]
fn clock_pause_step_resume_with_events() {
    let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 50);
    let mut log = EventLog::new();

    // Tick twice.
    clock.tick().unwrap();
    log.append(make_robot_event(clock.sim_time_ms(), "R-01"))
        .unwrap();
    clock.tick().unwrap();
    log.append(make_robot_event(clock.sim_time_ms(), "R-01"))
        .unwrap();

    // Pause, step once.
    clock.pause().unwrap();
    let step_time = clock.step();
    log.append(make_robot_event(step_time, "R-01")).unwrap();

    // Resume, tick once more.
    clock.resume().unwrap();
    clock.tick().unwrap();
    log.append(make_robot_event(clock.sim_time_ms(), "R-01"))
        .unwrap();

    assert_eq!(log.len(), 4);
    // Times: 50, 100, 150, 200.
    let events = log.events();
    assert_eq!(events[0].sim_time(), SimTime::from_ms(50));
    assert_eq!(events[1].sim_time(), SimTime::from_ms(100));
    assert_eq!(events[2].sim_time(), SimTime::from_ms(150));
    assert_eq!(events[3].sim_time(), SimTime::from_ms(200));
}

#[test]
fn multiple_events_per_tick() {
    let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 100);
    let mut log = EventLog::new();

    clock.tick().unwrap();
    let t = clock.sim_time_ms();

    // Multiple events at the same sim_time (allowed: >=, not strictly >).
    log.append(make_robot_event(t, "R-01")).unwrap();
    log.append(make_robot_event(t, "R-02")).unwrap();
    log.append(make_robot_event(t, "R-03")).unwrap();

    assert_eq!(log.len(), 3);
    assert_eq!(log.last_sim_time(), SimTime::from_ms(100));
}

#[test]
fn event_log_range_query_with_clock_ticks() {
    let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 100);
    let mut log = EventLog::new();

    for _ in 0..10 {
        let t = clock.tick().unwrap();
        log.append(make_robot_event(t, "R-01")).unwrap();
    }

    // Query events in the middle range [300ms, 700ms].
    let range = log
        .events_in_range(SimTime::from_ms(300), SimTime::from_ms(700))
        .expect("from <= to");
    assert_eq!(range.len(), 5); // ticks at 300, 400, 500, 600, 700
}

#[test]
fn event_log_json_roundtrip_preserves_clock_times() {
    let mut clock = SimClock::new(DeterminismLevel::FullyDeterministic, 200);
    let mut log = EventLog::new();

    for _ in 0..5 {
        let t = clock.tick().unwrap();
        log.append(make_robot_event(t, "R-01")).unwrap();
    }

    let json = log.to_json().unwrap();
    let restored = EventLog::from_json(&json).unwrap();

    assert_eq!(restored.len(), log.len());
    assert_eq!(restored.last_sim_time(), log.last_sim_time());
}
