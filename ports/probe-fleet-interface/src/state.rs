use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::types::CapabilityId;

// ── RobotOperatingMode ──────────────────────────────────────────────────

/// Operating mode of a robot (`domain_model` §3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotOperatingMode {
    #[default]
    Initializing,
    Idle,
    Navigating,
    Working,
    Avoiding,
    ManualControl,
    EmergencyStop,
    Fault,
}

// ── RobotStateUpdated ───────────────────────────────────────────────────

/// State snapshot pushed from Adapter → Core.
///
/// Contains the current pose, velocity, battery, and operating mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotStateUpdated {
    pub robot_id: Uuid,
    /// 2D position x (meters).
    pub x: f64,
    /// 2D position y (meters).
    pub y: f64,
    /// Orientation in radians.
    pub theta: f64,
    /// Linear velocity (m/s).
    pub velocity: f64,
    /// Battery level (0.0 – 1.0).
    pub battery: f64,
    /// Whether `x`/`y`/`theta` are resolved against the site map (VDA5050
    /// `agvPosition.localized`, 이월 A4-a).
    ///
    /// `false` means the robot has not localized yet: it still reports numbers
    /// — the protocol has no way not to — but they carry no map meaning. The
    /// distinction has to survive this hop, because a robot that has not
    /// localized reports the **origin**, and the origin is a real place on the
    /// map. Dropping the flag makes "I don't know where I am" indistinguishable
    /// from "I am at (0, 0)".
    ///
    /// Adapters that always know the ground truth (the simulator) report
    /// `true`, which is what [`RobotStateUpdated::new`] sets.
    #[serde(default = "localized_default")]
    pub localized: bool,
    pub mode: RobotOperatingMode,
    /// Active capabilities at this moment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_capabilities: Vec<CapabilityId>,
    /// Optional extra fields (vendor-specific telemetry).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<serde_json::Value>,
}

/// Serde default for [`RobotStateUpdated::localized`].
///
/// `true`, so a payload written before the field existed still deserializes as
/// "this pose means something" — the reading that every producer at the time
/// intended.
const fn localized_default() -> bool {
    true
}

impl RobotStateUpdated {
    /// A report whose pose is localized. Adapters that cannot resolve their
    /// pose yet should clear [`localized`](Self::localized) afterwards.
    #[must_use]
    pub fn new(robot_id: Uuid, x: f64, y: f64, theta: f64, mode: RobotOperatingMode) -> Self {
        debug_assert!(
            (0.0..=1.0).contains(&1.0),
            "battery default is always valid"
        );
        Self {
            robot_id,
            x,
            y,
            theta,
            velocity: 0.0,
            battery: 1.0,
            localized: true,
            mode,
            active_capabilities: Vec::new(),
            extra: None,
        }
    }

    /// Set battery level, clamping to `[0.0, 1.0]`.
    pub fn set_battery(&mut self, battery: f64) {
        debug_assert!(
            (0.0..=1.0).contains(&battery),
            "battery must be in [0.0, 1.0], got {battery}"
        );
        self.battery = battery.clamp(0.0, 1.0);
    }
}

// ── RobotTaskEvent ──────────────────────────────────────────────────────

/// Task progress event pushed from Adapter → Core.
///
/// Delivered via the event channel; this is how the Core learns about
/// actual execution results (BR-002: `AdapterAck` is receipt only).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotTaskEvent {
    TaskStarted {
        robot_id: Uuid,
        task_id: Uuid,
    },
    TaskProgress {
        robot_id: Uuid,
        task_id: Uuid,
        /// Progress ratio (0.0 – 1.0).
        progress: f64,
        /// Optional status message.
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    TaskCompleted {
        robot_id: Uuid,
        task_id: Uuid,
    },
    TaskFailed {
        robot_id: Uuid,
        task_id: Uuid,
        error: String,
    },
}

impl RobotTaskEvent {
    #[must_use]
    pub fn robot_id(&self) -> Uuid {
        match self {
            Self::TaskStarted { robot_id, .. }
            | Self::TaskProgress { robot_id, .. }
            | Self::TaskCompleted { robot_id, .. }
            | Self::TaskFailed { robot_id, .. } => *robot_id,
        }
    }

    /// Progress ratio if this is a `TaskProgress` event, `None` otherwise.
    ///
    /// The value should be in `[0.0, 1.0]` by convention. Use
    /// [`progress_clamped`](Self::progress_clamped) for a guaranteed-range value.
    #[must_use]
    pub fn progress(&self) -> Option<f64> {
        match self {
            Self::TaskProgress { progress, .. } => Some(*progress),
            _ => None,
        }
    }

    /// Clamped progress ratio in `[0.0, 1.0]`, or `None` if not a progress event.
    #[must_use]
    pub fn progress_clamped(&self) -> Option<f64> {
        self.progress().map(|p| p.clamp(0.0, 1.0))
    }

    #[must_use]
    pub fn task_id(&self) -> Uuid {
        match self {
            Self::TaskStarted { task_id, .. }
            | Self::TaskProgress { task_id, .. }
            | Self::TaskCompleted { task_id, .. }
            | Self::TaskFailed { task_id, .. } => *task_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tripwire (#105 리뷰): `RobotTaskEvent` 는 `#[non_exhaustive]` 라 fleet
    /// 서버가 미지 variant 를 wildcard 로 흡수한다(`fleet_core` 충전 사이클·미션
    /// 진행, `session` 포워딩). 흡수는 진행성 이벤트에만 보수적이다 — 미래의
    /// **종결성** variant(거부/취소 등)가 조용히 흡수되면 해당 미션이 영구
    /// in-flight 로 남는다. variant 를 추가하면 이 전수 match 가 컴파일을
    /// 깨뜨린다: 위 흡수 지점들의 폴백을 리뷰한 뒤 여기 인벤토리를 갱신하라.
    #[test]
    fn robot_task_event_variant_inventory_is_reviewed() {
        fn inventory(event: &RobotTaskEvent) -> &'static str {
            match event {
                RobotTaskEvent::TaskStarted { .. } => "TaskStarted",
                RobotTaskEvent::TaskProgress { .. } => "TaskProgress",
                RobotTaskEvent::TaskCompleted { .. } => "TaskCompleted",
                RobotTaskEvent::TaskFailed { .. } => "TaskFailed",
            }
        }
        let sample = RobotTaskEvent::TaskStarted {
            robot_id: Uuid::nil(),
            task_id: Uuid::nil(),
        };
        assert_eq!(inventory(&sample), "TaskStarted");
    }

    #[test]
    fn operating_mode_serde_roundtrip() {
        let modes = [
            RobotOperatingMode::Initializing,
            RobotOperatingMode::Idle,
            RobotOperatingMode::Navigating,
            RobotOperatingMode::Working,
            RobotOperatingMode::Avoiding,
            RobotOperatingMode::ManualControl,
            RobotOperatingMode::EmergencyStop,
            RobotOperatingMode::Fault,
        ];
        for mode in &modes {
            let json = serde_json::to_string(mode).unwrap();
            let parsed: RobotOperatingMode = serde_json::from_str(&json).unwrap();
            assert_eq!(&parsed, mode);
        }
    }

    // RATIONALE: bit-exact sentinel — constructor pass-through of f64 literals
    // (1.0, 2.0, 0.5) + default-init fields (velocity = 0.0, battery = 1.0).
    // No arithmetic transformation → strict equality is the correct contract.
    #[allow(clippy::float_cmp)]
    #[test]
    fn robot_state_updated_new() {
        let id = Uuid::new_v4();
        let state = RobotStateUpdated::new(id, 1.0, 2.0, 0.5, RobotOperatingMode::Idle);
        assert_eq!(state.robot_id, id);
        assert_eq!(state.x, 1.0);
        assert_eq!(state.y, 2.0);
        assert_eq!(state.theta, 0.5);
        assert_eq!(state.velocity, 0.0);
        assert_eq!(state.battery, 1.0);
        assert_eq!(state.mode, RobotOperatingMode::Idle);
    }

    /// 이월 A4-a — the constructor asserts a pose, so it is localized. Adapters
    /// that cannot resolve one clear the flag explicitly.
    #[test]
    fn robot_state_updated_new_is_localized() {
        let state = RobotStateUpdated::new(Uuid::nil(), 0.0, 0.0, 0.0, RobotOperatingMode::Idle);
        assert!(state.localized);
    }

    /// A payload written before the field existed must not read back as "not
    /// localized" — every producer at the time meant the pose to count.
    #[test]
    fn missing_localized_deserializes_as_localized() {
        let json = r#"{"robot_id":"00000000-0000-0000-0000-000000000000",
            "x":1.0,"y":2.0,"theta":0.0,"velocity":0.0,"battery":1.0,"mode":"Idle"}"#;
        let parsed: RobotStateUpdated = serde_json::from_str(json).unwrap();
        assert!(parsed.localized);
    }

    #[test]
    fn robot_state_updated_serde_roundtrip() {
        let state = RobotStateUpdated::new(
            Uuid::new_v4(),
            10.0,
            20.0,
            1.57,
            RobotOperatingMode::Navigating,
        );
        let json = serde_json::to_string(&state).unwrap();
        let parsed: RobotStateUpdated = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.robot_id, state.robot_id);
        assert_eq!(parsed.mode, RobotOperatingMode::Navigating);
    }

    #[test]
    fn robot_task_event_accessors() {
        let rid = Uuid::new_v4();
        let tid = Uuid::new_v4();
        let events: Vec<RobotTaskEvent> = vec![
            RobotTaskEvent::TaskStarted {
                robot_id: rid,
                task_id: tid,
            },
            RobotTaskEvent::TaskProgress {
                robot_id: rid,
                task_id: tid,
                progress: 0.5,
                message: None,
            },
            RobotTaskEvent::TaskCompleted {
                robot_id: rid,
                task_id: tid,
            },
            RobotTaskEvent::TaskFailed {
                robot_id: rid,
                task_id: tid,
                error: "timeout".into(),
            },
        ];
        for event in &events {
            assert_eq!(event.robot_id(), rid);
            assert_eq!(event.task_id(), tid);
        }
    }

    #[test]
    fn robot_task_event_serde_roundtrip() {
        let rid = Uuid::new_v4();
        let tid = Uuid::new_v4();
        let event = RobotTaskEvent::TaskProgress {
            robot_id: rid,
            task_id: tid,
            progress: 0.75,
            message: Some("approaching target".into()),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: RobotTaskEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.robot_id(), rid);
        assert_eq!(parsed.task_id(), tid);
    }
}
