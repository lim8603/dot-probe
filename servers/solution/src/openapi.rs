//! `OpenAPI` component-schema export — the schema-first half of the list
//! contract.
//!
//! Entity DTOs derive `utoipa::ToSchema` and are registered here; the
//! `solution-openapi` bin prints the document, and the client turns it into
//! TypeScript types (`npm run gen:api` → `client/src/api/generated.ts`). That
//! makes the Rust structs the single source of truth for entity shapes, so a
//! hand-mirrored client type cannot drift from the server.
//!
//! Deliberately schemas-only: no `paths(...)` are registered, the generic
//! `Paged<T>` envelope stays a hand-written client generic (guarded by
//! `page::tests::envelope_field_names`), and paths can be added per endpoint
//! when they start paying rent.

use utoipa::OpenApi;

use crate::cad;
use crate::entities::{
    agent_discovery, audit, batch, capabilities, drive_limits, equipment_kinds, equipment_types,
    equipments, fleet_pairs, gate_catalog, host_clocks, job_templates, map_versions, maps,
    organizations, overlays, payload_instances, payload_tags, payloads, promotion_gates, protocols,
    reference_sheet, robot_alarm_catalog, robot_instances, robot_models, robot_settings, settings,
    signups, simulation_jobs, solution_overrides, solutions, sw_autostart, sw_instances,
    sw_operations, sw_packages, sw_releases, sw_update_signals, users, work_instruction_packs,
    world_packs,
};

/// Aggregated component schemas for every master-data entity.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Probe Solution Server API",
        description = "Master baseline-data CRUD + solution lifecycle. Lists take `?page&page_size&sort=field:asc&filter[field]=v` and return `{ items, page, page_size, total }`.",
        version = env!("CARGO_PKG_VERSION")
    ),
    components(schemas(
        probe_fleet_interface::policy::PolicyDocument,
        probe_fleet_interface::policy::PayloadHold,
        probe_fleet_interface::policy::Charge,
        probe_fleet_interface::policy::Work,
        probe_fleet_interface::policy::Traffic,
        probe_fleet_interface::policy::Stop,
        probe_fleet_interface::policy::Restart,
        probe_fleet_interface::policy::EvidenceGrade,
        probe_fleet_interface::policy::ExceptionReport,
        probe_fleet_interface::policy::HeldOnStop,
        probe_fleet_interface::policy::LadenCancel,
        probe_fleet_interface::policy::OnMismatch,
        probe_fleet_interface::policy::TargetNaming,
        probe_fleet_interface::policy::ChargeDone,
        probe_fleet_interface::policy::WorkDone,
        probe_fleet_interface::policy::LadenYield,
        probe_fleet_interface::policy::GiveWayTo,
        probe_fleet_interface::policy::SpeedCapMode,
        probe_fleet_interface::policy::UnstartedOnStop,
        probe_fleet_interface::policy::Quarantine,
        users::User,
        users::CreateUser,
        users::UpdateUser,
        users::SetPassword,
        users::SetLock,
        users::UserActivity,
        signups::SignUp,
        signups::SignedUp,
        signups::Activate,
        probe_rest::ErrorBody,
        crate::message_codes::MessageCode,
        batch::SerialSpec,
        organizations::Organization,
        organizations::UpsertOrganization,
        organizations::OrganizationReferences,
        organizations::ReferenceCount,
        robot_models::RobotModel,
        robot_models::RobotCatalog,
        robot_models::RobotKindEntry,
        robot_models::RobotFamily,
        robot_models::UpsertRobotModel,
        robot_instances::RobotInstance,
        robot_instances::UpsertRobotInstance,
        robot_instances::BatchRobotInstances,
        robot_instances::SwapRobotModel,
        crate::robot_counters::RobotCountersView,
        crate::robot_counters::Reported,
        crate::robot_counters::ReportedRow,
        crate::robot_counters::CounterValue,
        crate::robot_counters::PartCounters,
        crate::entities::robot_instances::PartReplacement,
        crate::entities::robot_instances::BaselineRequest,
        settings::Setting,
        settings::SettingRange,
        settings::SetSetting,
        fleet_pairs::FleetPair,
        fleet_pairs::PairUser,
        fleet_pairs::CreateFleetPair,
        fleet_pairs::SetPairDatabases,
        probe_fleet_interface::pair_settings::PairSettings,
        probe_fleet_interface::pair_settings::HaMode,
        probe_fleet_interface::pair_settings::HaDb,
        crate::fleet_pair_databases::HostDatabase,
        host_clocks::HostClock,
        host_clocks::HostClocks,
        host_clocks::SetClockManagement,
        host_clocks::SyncHosts,
        crate::time_roles::SyncRun,
        crate::time_roles::SyncResult,
        capabilities::CapabilityEntry,
        equipment_kinds::EquipmentKindDef,
        equipment_types::EquipmentType,
        equipment_types::UpsertEquipmentType,
        equipments::Equipment,
        equipments::EquipmentPort,
        equipments::UpsertEquipment,
        equipments::BatchEquipments,
        protocols::Protocol,
        protocols::ReferencedBy,
        protocols::ProtocolReference,
        protocols::ProtocolVersion,
        protocols::ProtocolBody,
        protocols::SignalMap,
        protocols::Signal,
        protocols::Stage,
        protocols::UpsertProtocol,
        protocols::CloneProtocol,
        payloads::Payload,
        payloads::UpsertPayload,
        payloads::HandlingKind,
        payloads::LabelRuleKind,
        payload_tags::PayloadTag,
        payload_tags::UpsertPayloadTag,
        drive_limits::PayloadLimits,
        drive_limits::UpsertPayloadLimits,
        robot_settings::RobotModelSettings,
        robot_settings::UpsertRobotModelSettings,
        robot_settings::RobotModelSettingsRefused,
        probe_fleet_interface::robot_settings::ModelSettings,
        probe_fleet_interface::robot_settings::SettingLimit,
        probe_fleet_interface::robot_settings::StartWarningSettings,
        probe_fleet_interface::robot_settings::StartUpSettings,
        probe_fleet_interface::robot_settings::AfterChargeSettings,
        probe_fleet_interface::robot_settings::DockingSettings,
        probe_fleet_interface::robot_settings::ForkSettings,
        probe_fleet_interface::robot_settings::ForkLeave,
        probe_fleet_interface::robot_settings::PanelSettings,
        probe_fleet_interface::robot_settings::BatteryTemperature,
        probe_fleet_interface::robot_settings::AlarmSettings,
        probe_fleet_interface::robot_settings::AlarmSetting,
        probe_fleet_interface::robot_settings::AlarmStop,
        probe_fleet_interface::robot_settings::Faces,
        probe_fleet_interface::robot_settings::BrakingSettings,
        probe_fleet_interface::robot_settings::PreciseDriveSettings,
        probe_fleet_interface::robot_settings::names::NamedRefusal,
        probe_fleet_interface::robot_settings::names::SettingPath,
        probe_fleet_interface::robot_settings::names::SettingRefusalReason,
        probe_fleet_interface::AlarmGrade,
        probe_fleet_interface::AlarmCategory,
        robot_alarm_catalog::RobotAlarmCatalog,
        robot_alarm_catalog::RobotAlarm,
        robot_alarm_catalog::AlarmHeld,
        robot_alarm_catalog::AlarmChoice,
        payload_instances::PayloadInstance,
        payload_instances::UpsertPayloadInstance,
        payload_instances::BatchPayloadInstances,
        payload_instances::SwapPayloadType,
        payload_instances::CorrectPayloadTracking,
        payload_instances::PayloadPlace,
        maps::Map,
        maps::UpsertMap,
        cad::LayerSemantic,
        cad::CrsParams,
        cad::Extent,
        map_versions::MapVersion,
        map_versions::MapVersionJob,
        map_versions::LayerMapping,
        map_versions::LayerAssignment,
        map_versions::PublishMapVersion,
        map_versions::PublishVectorVersion,
        map_versions::PublishBlankVersion,
        map_versions::RepublishVersion,
        map_versions::VectorSource,
        map_versions::VectorLayer,
        map_versions::VectorSegment,
        map_versions::MapVersionSource,
        map_versions::ImportAnalysis,
        map_versions::AnalyzedLayer,
        overlays::Overlay,
        overlays::UpsertOverlay,
        job_templates::JobTemplate,
        job_templates::UpsertJobTemplate,
        job_templates::JobTemplateVersion,
        job_templates::JobTemplateReference,
        simulation_jobs::SimulationJob,
        simulation_jobs::CreateSimulationJob,
        simulation_jobs::UpdateSimulationJob,
        simulation_jobs::FirstFiring,
        simulation_jobs::SimulationReservation,
        simulation_jobs::UpsertSimulationReservation,
        solutions::Solution,
        solutions::SolutionRow,
        solutions::CreateSolution,
        solutions::UpdateSolution,
        solutions::SetProfile,
        solutions::SetAssignments,
        solutions::SetFleet,
        solutions::CloneSolution,
        solutions::FleetConsole,
        solutions::OrderSimConsole,
        solutions::PromoteRequest,
        solutions::PromoteOutcome,
        solutions::SyncFleetOutcome,
        solutions::SyncSimulationOutcome,
        solution_overrides::SolutionOverride,
        solution_overrides::SetOverride,
        crate::override_delivery::OverrideDelivery,
        promotion_gates::PromotionGate,
        promotion_gates::CreateGate,
        promotion_gates::CheckInput,
        gate_catalog::CheckSpec,
        gate_catalog::CheckResult,
        gate_catalog::CheckStatus,
        gate_catalog::GateGroup,
        gate_catalog::GateSeverity,
        gate_catalog::GateWaiver,
        solutions::WaiveCheck,
        reference_sheet::ReferenceSheet,
        reference_sheet::SheetSolution,
        reference_sheet::SheetZone,
        reference_sheet::SheetNode,
        reference_sheet::SheetEquipment,
        reference_sheet::SheetPort,
        reference_sheet::SheetPayloadType,
        reference_sheet::SheetJobTemplate,
        reference_sheet::SheetSlot,
        audit::AuditEntry,
        sw_packages::SwPackage,
        sw_packages::SwPackageRow,
        sw_packages::UpsertSwPackage,
        sw_packages::TargetDeviceType,
        sw_releases::SwRelease,
        sw_releases::SwReleaseRow,
        sw_releases::SwReleaseArtifact,
        sw_releases::SwReleaseDetail,
        sw_releases::DeployRequest,
        sw_releases::ReleaseOs,
        sw_instances::SwInstance,
        sw_instances::SwInstanceRow,
        sw_instances::UpsertSwInstance,
        sw_operations::ControlRequest,
        sw_operations::RestartOptionRequest,
        sw_autostart::AutostartValues,
        sw_autostart::AutostartOverride,
        sw_autostart::InstallAutostart,
        sw_operations::InstallRequest,
        sw_update_signals::SwUpdateSignal,
        // Discovery and approval. A `ToSchema` type left unregistered here would push
        // the client into mirroring it by hand — the kind of drift the generated
        // types exist to prevent.
        agent_discovery::AgentCandidate,
        agent_discovery::ApproveCandidate,
        agent_discovery::RebindCandidate,
        agent_discovery::CandidateHostInfo,
        agent_discovery::CandidateHostReport,
        agent_discovery::HostMatch,
        agent_discovery::ScanRequest,
        work_instruction_packs::WorkInstructionPack,
        work_instruction_packs::InstructionStep,
        work_instruction_packs::PackDetail,
        work_instruction_packs::StepInput,
        work_instruction_packs::UpsertPack,
        work_instruction_packs::WorkInstructionVersion,
        work_instruction_packs::WorkInstructionReference,
        world_packs::WorldPackRow,
    ))
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entity schema must be present in the exported document — a
    /// missing `ToSchema` registration would silently drop the type from the
    /// client codegen.
    #[test]
    fn all_entity_schemas_are_registered() {
        let doc = ApiDoc::openapi();
        let schemas = doc.components.expect("components").schemas;
        for name in [
            "User",
            "Organization",
            "RobotModel",
            "RobotInstance",
            "EquipmentKindDef",
            "EquipmentType",
            "Equipment",
            "Protocol",
            "ProtocolVersion",
            "Payload",
            "PayloadInstance",
            "Map",
            "Overlay",
            "JobTemplate",
            "SimulationJob",
            "SimulationReservation",
            "Solution",
            "PromotionGate",
            "SwPackage",
            "WorkInstructionPack",
            "WorkInstructionVersion",
            "JobTemplateVersion",
            "WorldPackRow",
            "ReferenceSheet",
            "ErrorBody",
            "MessageCode",
        ] {
            assert!(schemas.contains_key(name), "schema {name} missing");
        }
    }

    /// `password_hash` must never appear in the exported `User` schema.
    #[test]
    fn user_schema_hides_password_hash() {
        let json = serde_json::to_string(&ApiDoc::openapi()).expect("serialize openapi");
        assert!(
            !json.contains("password_hash"),
            "password_hash leaked into the schema"
        );
    }

    /// The committed `openapi.json` must match the live `ApiDoc` — otherwise a
    /// DTO change that skipped regeneration silently reintroduces the schema drift
    /// this module exists to prevent. The client-side half (`generated.ts`) is
    /// guarded by a CI `gen:api` diff step.
    #[test]
    fn committed_openapi_json_is_current() {
        let committed: serde_json::Value = serde_json::from_str(include_str!("../openapi.json"))
            .expect("parse committed openapi.json");
        let current =
            serde_json::to_value(ApiDoc::openapi()).expect("serialize live OpenAPI document");
        assert_eq!(
            committed, current,
            "openapi.json is stale — regenerate: cargo run -p probe-solution-server --bin solution-openapi > servers/solution/openapi.json && cd client && npm run gen:api"
        );
    }
}
