//! Algo / Device / Attachment factories — the concrete assembly registry.
//!
//! This is the layer ADR-016 says may depend on `plugins/`: it maps the
//! plugin-selector strings in a [`ModelConfig`](probe_runtime::ModelConfig)
//! onto concrete plugin constructors. The schema lives in `core/probe-runtime`
//! (plugin-agnostic); the string → constructor knowledge lives here.
//!
//! Selectors are feature-gated (ADR-006 §3.3): a build without the `reflector`
//! / `virtual` feature reports [`FactoryError::FeatureDisabled`] rather than
//! silently substituting, so a misconfigured deployment fails fast.

use std::fmt;

use probe_localization::{LocalizationPort, StubLocalization};
use probe_navigation::{NavigationPort, StubNavigation};
use probe_perception::{PerceptionPort, StubPerception};
use probe_robot::Pose;
use probe_runtime::attachment_runtime::AttachmentRuntime;
use probe_runtime::config::{AlgoChoice, AttachmentSection, DeviceSection, SimulationLevel};

#[cfg(feature = "virtual")]
use probe_device::Connectable;

/// Error assembling a plugin from config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactoryError {
    /// The selector string is not known for this slot.
    UnknownKind { slot: &'static str, kind: String },
    /// The selector is known but its feature was not compiled in.
    // RATIONALE (dead_code): only constructed in builds that disable a feature
    // (e.g. `--no-default-features`); under the default feature set every
    // selector's feature is present, so this arm is never taken there.
    #[allow(dead_code)]
    FeatureDisabled {
        slot: &'static str,
        kind: String,
        feature: &'static str,
    },
    /// The model asks for something that is not implemented yet.
    NotImplemented(&'static str),
}

impl fmt::Display for FactoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKind { slot, kind } => {
                write!(f, "unknown {slot} type '{kind}'")
            }
            Self::FeatureDisabled {
                slot,
                kind,
                feature,
            } => write!(
                f,
                "{slot} type '{kind}' requires the '{feature}' feature (not compiled in)"
            ),
            Self::NotImplemented(what) => write!(f, "not implemented yet: {what}"),
        }
    }
}

impl std::error::Error for FactoryError {}

/// Reads a float param, falling back to `default`.
#[cfg(feature = "virtual")]
fn float_param(
    params: &std::collections::BTreeMap<String, toml::Value>,
    key: &str,
    default: f64,
) -> f64 {
    params
        .get(key)
        .and_then(toml::Value::as_float)
        .unwrap_or(default)
}

// ── AlgoFactory ──────────────────────────────────────────────────────────

/// Builds the localization strategy named by `choice`.
///
/// # Errors
/// [`FactoryError`] if the selector is unknown or its feature is disabled.
/// The localization a model runs: the simulated one for a robot simulated down to its
/// localization, else the configured algorithm (ADR-011).
///
/// # Errors
/// [`FactoryError::NotImplemented`] for sensor-level simulation, which has no simulated
/// scanner yet; otherwise as [`build_localization`].
pub fn localization_for(
    choice: &AlgoChoice,
    simulation: Option<SimulationLevel>,
) -> Result<Box<dyn LocalizationPort>, FactoryError> {
    match simulation {
        Some(SimulationLevel::Localization) => Ok(Box::new(StubLocalization::new(Pose::ORIGIN))),
        Some(SimulationLevel::Sensor) => Err(FactoryError::NotImplemented(
            "sensor-level simulation: no simulated scanner feeds the localization yet; \
             use [simulation] level = \"localization\"",
        )),
        None => build_localization(choice),
    }
}

pub fn build_localization(choice: &AlgoChoice) -> Result<Box<dyn LocalizationPort>, FactoryError> {
    match choice.kind.as_str() {
        "stub" => Ok(Box::new(StubLocalization::new(Pose::ORIGIN))),
        #[cfg(feature = "reflector")]
        "reflector" => {
            use probe_localization_reflector::{
                Landmark, ReflectorConfig, ReflectorLocalization, ReflectorMap, ReflectorType,
            };
            // A small default landmark map — a deployment overrides this from
            // its map pack (follow-up); here it proves the strategy assembles.
            let map = ReflectorMap::new(vec![
                Landmark {
                    id: 1,
                    x: 0.0,
                    y: 0.0,
                    reflector_type: ReflectorType::Cylindrical,
                },
                Landmark {
                    id: 2,
                    x: 5.0,
                    y: 0.0,
                    reflector_type: ReflectorType::Cylindrical,
                },
                Landmark {
                    id: 3,
                    x: 0.0,
                    y: 5.0,
                    reflector_type: ReflectorType::Cylindrical,
                },
            ]);
            Ok(Box::new(ReflectorLocalization::new(
                ReflectorConfig::default(),
                map,
            )))
        }
        #[cfg(not(feature = "reflector"))]
        "reflector" => Err(FactoryError::FeatureDisabled {
            slot: "localization",
            kind: "reflector".to_string(),
            feature: "reflector",
        }),
        other => Err(FactoryError::UnknownKind {
            slot: "localization",
            kind: other.to_string(),
        }),
    }
}

/// Builds the navigation strategy named by `choice`.
///
/// Only `"stub"` is wired today; the hierarchical-MPPI navigator has a
/// composite constructor (dynamics + cost set + grid) whose config-driven
/// assembly is a follow-up.
///
/// # Errors
/// [`FactoryError::UnknownKind`] for any non-`"stub"` selector.
pub fn build_navigation(choice: &AlgoChoice) -> Result<Box<dyn NavigationPort>, FactoryError> {
    match choice.kind.as_str() {
        "stub" => Ok(Box::new(StubNavigation::new())),
        other => Err(FactoryError::UnknownKind {
            slot: "navigation",
            kind: other.to_string(),
        }),
    }
}

/// Builds the perception strategy named by `choice`.
///
/// Only `"stub"` is wired today (the traversal-grid crate is a data structure,
/// not yet a `PerceptionPort` plugin).
///
/// # Errors
/// [`FactoryError::UnknownKind`] for any non-`"stub"` selector.
pub fn build_perception(choice: &AlgoChoice) -> Result<Box<dyn PerceptionPort>, FactoryError> {
    match choice.kind.as_str() {
        "stub" => Ok(Box::new(StubPerception::new())),
        other => Err(FactoryError::UnknownKind {
            slot: "perception",
            kind: other.to_string(),
        }),
    }
}

// ── DeviceFactory ────────────────────────────────────────────────────────

/// Builds a Connectable device driver from a device config section.
///
/// # Errors
/// [`FactoryError`] if the selector is unknown or its feature is disabled.
#[cfg(feature = "virtual")]
pub fn build_device(section: &DeviceSection) -> Result<Box<dyn Connectable + Send>, FactoryError> {
    match section.kind.as_str() {
        "virtual_battery" => {
            let soc = float_param(&section.params, "initial_soc", 0.9);
            let drain = float_param(&section.params, "drain_per_cycle", 0.001);
            #[allow(clippy::cast_possible_truncation)]
            // RATIONALE: SOC / drain are [0, 1] ratios; the f64→f32 narrowing
            // for the VirtualBattery API loses no meaningful precision.
            Ok(Box::new(probe_device_bms_virtual::VirtualBattery::new(
                section.id.clone(),
                soc as f32,
                drain as f32,
            )))
        }
        other => Err(FactoryError::UnknownKind {
            slot: "device",
            kind: other.to_string(),
        }),
    }
}

/// Stub when no virtual-device feature is compiled in: every device kind is
/// unavailable.
///
/// # Errors
/// Always [`FactoryError::FeatureDisabled`].
#[cfg(not(feature = "virtual"))]
pub fn build_device(
    section: &DeviceSection,
) -> Result<Box<dyn probe_device::Connectable + Send>, FactoryError> {
    Err(FactoryError::FeatureDisabled {
        slot: "device",
        kind: section.kind.clone(),
        feature: "virtual",
    })
}

// ── AttachmentFactory ────────────────────────────────────────────────────

/// Builds a Direct-Control attachment sub-runtime from an attachment section.
///
/// # Errors
/// [`FactoryError`] if the selector is unknown or its feature is disabled.
pub fn build_attachment(section: &AttachmentSection) -> Result<AttachmentRuntime, FactoryError> {
    match section.kind.as_str() {
        #[cfg(feature = "virtual")]
        "virtual_lift" => {
            let rate = float_param(&section.params, "rate_m_s", 0.1);
            let up = float_param(&section.params, "up_limit_m", 1.0);
            Ok(AttachmentRuntime::lift(
                section.id.clone(),
                probe_attachment_lift_virtual::VirtualLift::new(section.id.clone(), rate, up),
            ))
        }
        #[cfg(not(feature = "virtual"))]
        "virtual_lift" => Err(FactoryError::FeatureDisabled {
            slot: "attachment",
            kind: "virtual_lift".to_string(),
            feature: "virtual",
        }),
        other => Err(FactoryError::UnknownKind {
            slot: "attachment",
            kind: other.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "virtual")]
    use probe_runtime::config::ModelConfig;

    fn choice(kind: &str) -> AlgoChoice {
        AlgoChoice {
            kind: kind.to_string(),
            source: None,
            initial_pose_timeout_s: None,
        }
    }

    #[test]
    fn a_simulated_localization_replaces_the_configured_one() {
        let simulated =
            localization_for(&choice("reflector"), Some(SimulationLevel::Localization)).unwrap();
        assert_eq!(simulated.name(), "StubLocalization");
        let err = localization_for(&choice("reflector"), Some(SimulationLevel::Sensor))
            .err()
            .expect("sensor-level simulation is refused");
        assert!(err.to_string().contains("not implemented yet"), "{err}");
        assert!(localization_for(&choice("stub"), None).is_ok());
    }

    #[test]
    fn localization_stub_and_unknown() {
        assert!(
            !build_localization(&choice("stub"))
                .unwrap()
                .name()
                .is_empty()
        );
        // `Box<dyn LocalizationPort>` is not Debug, so match instead of unwrap_err.
        assert!(matches!(
            build_localization(&choice("nope")),
            Err(FactoryError::UnknownKind {
                slot: "localization",
                ..
            })
        ));
    }

    #[cfg(feature = "reflector")]
    #[test]
    fn localization_reflector_assembles() {
        // Reflector strategy builds without panicking and reports its name.
        let port = build_localization(&choice("reflector")).unwrap();
        assert!(!port.name().is_empty());
    }

    #[test]
    fn navigation_and_perception_stub() {
        assert!(build_navigation(&choice("stub")).is_ok());
        assert!(build_perception(&choice("stub")).is_ok());
        assert!(build_navigation(&choice("mppi")).is_err());
    }

    #[cfg(feature = "virtual")]
    #[test]
    fn device_and_attachment_from_full_config() {
        let cfg = ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml"))
            .expect("default model config parses");

        // Device factory builds the virtual battery.
        assert_eq!(cfg.devices.len(), 1);
        assert!(build_device(&cfg.devices[0]).is_ok());

        // Attachment factory builds the virtual lift sub-runtime.
        let att = cfg.attachment.expect("attachment section present");
        let rt = build_attachment(&att).unwrap();
        assert_eq!(rt.attachment_type(), probe_attachment::AttachmentType::Lift);
    }

    #[cfg(feature = "virtual")]
    #[test]
    fn unknown_device_kind_errors() {
        let cfg = ModelConfig::from_toml_str(
            "[robot]\nname = \"x\"\n[[devices]]\nid = \"d\"\ntype = \"mystery\"\n",
        )
        .unwrap();
        assert!(matches!(
            build_device(&cfg.devices[0]),
            Err(FactoryError::UnknownKind { slot: "device", .. })
        ));
    }
}
