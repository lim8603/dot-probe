//! The codes of the messages this server words for a person. A message travels as a
//! code, named values, and an English sentence for whoever does not know the code;
//! the console words it in the operator's language under `server.<code>` of its
//! `solution` locale. See ADR-076.
//!
//! A value never holds words to translate: words among the values are a
//! [`Message`] of their own, and where a sentence differs by more than a name or a
//! number, it is another code.

use std::fmt;

use serde::Serialize;
use serde_json::{Value, json};
use utoipa::openapi::schema::{ObjectBuilder, Type};
use utoipa::openapi::{RefOr, Schema};

use crate::entities::gate_catalog::detail_codes;

/// A live solution has no assembled world pack to run.
pub const LIVE_NEEDS_WORLD_PACK: &str = "live_needs_world_pack";
/// A rollback has no recorded pack to bring back.
pub const ROLLBACK_PACK_MISSING: &str = "rollback_pack_missing";
/// The recorded pack does not read, or does not match its hash.
pub const ROLLBACK_PACK_MISMATCH: &str = "rollback_pack_mismatch";
/// The solution changed while the promotion was judged.
pub const CHANGED_WHILE_PROMOTING: &str = "changed_while_promoting";
/// A solution out of draft keeps its simulation scenarios as they are. Params:
/// `solution`.
pub const SIMULATION_NOT_DRAFT: &str = "simulation_not_draft";
/// A simulation start with neither simulator chosen.
pub const SIMULATORS_MISSING: &str = "solution.simulators_missing";
/// A simulation start with no order simulator chosen.
pub const ORDER_SIMULATOR_MISSING: &str = "solution.order_simulator_missing";
/// A simulation start with no robot simulator chosen.
pub const ROBOT_SIMULATOR_MISSING: &str = "solution.robot_simulator_missing";

// Every row, database constraint and optimistic lock.
pub const RESOURCE_NOT_FOUND: &str = "resource.not_found";
pub const RESOURCE_CHANGED: &str = "resource.changed";
pub const RECORD_DUPLICATE: &str = "record.duplicate";
pub const RECORD_REFERENCE_INVALID: &str = "record.reference_invalid";
pub const RECORD_CHECK_VIOLATED: &str = "record.check_violated";

// Names and serials that must be unique.
pub const EQUIPMENT_TYPE_NAME_TAKEN: &str = "equipment_type.name_taken";
pub const ORGANIZATION_CODE_TAKEN: &str = "organization.code_taken";
pub const ORGANIZATION_NAME_TAKEN: &str = "organization.name_taken";
pub const PAYLOAD_TAG_NAME_TAKEN: &str = "payload_tag.name_taken";
pub const PAYLOAD_NAME_TAKEN: &str = "payload.name_taken";
pub const PROTOCOL_NAME_TAKEN: &str = "protocol.name_taken";
pub const PAYLOAD_INSTANCE_SERIAL_TAKEN: &str = "payload_instance.serial_taken";
pub const ROBOT_INSTANCE_SERIAL_TAKEN: &str = "robot_instance.serial_taken";
pub const SW_PACKAGE_NAME_TAKEN: &str = "sw_package.name_taken";
pub const RELEASE_VERSION_TAKEN: &str = "release.version_taken";
pub const RELEASE_OS_REGISTERED: &str = "release.os_registered";
pub const RELEASE_BUILD_REGISTERED: &str = "release.build_registered";
pub const USER_USERNAME_TAKEN: &str = "user.username_taken";
pub const SW_INSTANCE_AGENT_REGISTERED: &str = "sw_instance.agent_registered";
pub const SW_INSTANCE_DUPLICATE_ON_HOST: &str = "sw_instance.duplicate_on_host";
pub const FLEET_PAIR_NAME_TAKEN: &str = "fleet_pair.name_taken";
pub const FLEET_PAIR_INSTALL_PAIRED: &str = "fleet_pair.install_paired";
pub const SOLUTION_LIVE_EXISTS: &str = "solution.live_exists";
pub const SIMULATION_JOB_ALREADY_ACTIVE: &str = "simulation.job_already_active";

// Deleting what something else still holds.
pub const RELEASE_INSTALLED: &str = "release.installed";
pub const SW_PACKAGE_HAS_RELEASES: &str = "sw_package.has_releases";
pub const SW_INSTANCE_HOSTS_INSTALLS: &str = "sw_instance.hosts_installs";
pub const SW_INSTANCE_USED_BY_SOLUTION: &str = "sw_instance.used_by_solution";
pub const SW_INSTANCE_IN_FLEET_PAIR: &str = "sw_instance.in_fleet_pair";
pub const EQUIPMENT_HAS_INSTALL: &str = "equipment.has_install";
pub const ROBOT_INSTANCE_HAS_INSTALL: &str = "robot_instance.has_install";

// Signing in and the account rules.
pub const AUTH_INVALID_CREDENTIALS: &str = "auth.invalid_credentials";
pub const AUTH_USER_GONE: &str = "auth.user_gone";
pub const AUTH_ACCOUNT_DISABLED: &str = "auth.account_disabled";
/// The password is right, and an administrator has yet to activate the account.
pub const AUTH_AWAITING_ACTIVATION: &str = "auth.awaiting_activation";
/// As many accounts wait for activation as may. Params: `max`.
pub const AUTH_SIGNUPS_FULL: &str = "auth.signups_full";
pub const ACCOUNT_LOCKED: &str = "account.locked";
pub const ACCOUNT_LOCKED_AFTER_FAILURES: &str = "account.locked_after_failures";
pub const USER_USERNAME_RESERVED: &str = "user.username_reserved";
/// Blank, longer than `max` characters, or with a space at an end. Params: `max`.
pub const USER_USERNAME_INVALID: &str = "user.username_invalid";
/// It signed up and is activated first (`PUT /users/{id}/activation`), then changed.
pub const USER_AWAITING_ACTIVATION: &str = "user.awaiting_activation";
/// There is nothing to activate: the account is active.
pub const USER_NOT_AWAITING_ACTIVATION: &str = "user.not_awaiting_activation";
pub const USER_PASSWORD_TOO_SHORT: &str = "user.password_too_short";
pub const USER_PASSWORD_TOO_LONG: &str = "user.password_too_long";
pub const USER_LOCK_SELF: &str = "user.lock_self";
pub const USER_DELETE_SELF: &str = "user.delete_self";
pub const USER_LAST_ADMINISTRATOR_ROLE: &str = "user.last_administrator_role";
pub const USER_LAST_ADMINISTRATOR_DELETE: &str = "user.last_administrator_delete";

// What the signed-in role may not do.
pub const PERMISSION_USER_MANAGEMENT: &str = "permission.user_management";
pub const PERMISSION_ASSIGN_ROLE: &str = "permission.assign_role";
pub const PERMISSION_EDIT_ACCOUNT: &str = "permission.edit_account";
pub const PERMISSION_SET_PASSWORD: &str = "permission.set_password";
pub const PERMISSION_LOCK_ACCOUNT: &str = "permission.lock_account";
pub const PERMISSION_DELETE_ACCOUNT: &str = "permission.delete_account";
pub const PERMISSION_PROMOTION: &str = "permission.promotion";
pub const PERMISSION_SOFTWARE_INSTALL: &str = "permission.software_install";
pub const PERMISSION_SOFTWARE_REGISTER: &str = "permission.software_register";
pub const PERMISSION_FORCE_STOP: &str = "permission.force_stop";
pub const PERMISSION_MASTER_WRITE: &str = "permission.master_write";
pub const PERMISSION_CONFIRM_STOP: &str = "permission.confirm_stop";
pub const PERMISSION_SOLUTION_OPERATE: &str = "permission.solution_operate";
pub const PERMISSION_OVERRIDE_WRITE: &str = "permission.override_write";
pub const PERMISSION_SIMULATION: &str = "permission.simulation";
pub const PERMISSION_PART_REPLACEMENT: &str = "permission.part_replacement";
pub const PERMISSION_FACTORY_BASELINE: &str = "permission.factory_baseline";
pub const PERMISSION_COUNTERS_RESTORE: &str = "permission.counters_restore";

// Host agents and discovery.
pub const AGENT_NO_SCAN_TARGET: &str = "agent.no_scan_target";
pub const AGENT_SCAN_TARGET_INVALID: &str = "agent.scan_target_invalid";
pub const AGENT_CLONED: &str = "agent.cloned";
pub const AGENT_NO_BUILD_FOR_OS: &str = "agent.no_build_for_os";
pub const AGENT_ENROLLED_HERE_BEFORE: &str = "agent.enrolled_here_before";
pub const AGENT_ENROLLED_ELSEWHERE: &str = "agent.enrolled_elsewhere";
pub const AGENT_UNADDRESSABLE: &str = "agent.unaddressable";
pub const AGENT_UNREACHABLE: &str = "agent.unreachable";
pub const AGENT_DESCRIBE_REFUSED: &str = "agent.describe_refused";
pub const AGENT_CLONED_IDENTITY: &str = "agent.cloned_identity";
pub const AGENT_ALREADY_THIS_ROW: &str = "agent.already_this_row";
pub const AGENT_IDENTITY_TAKEN: &str = "agent.identity_taken";
pub const AGENT_ROW_NOT_HOST_AGENT: &str = "agent.row_not_host_agent";
pub const AGENT_OTHER_OS: &str = "agent.other_os";
pub const SW_INSTANCE_NO_HOST_AGENT: &str = "sw_instance.no_host_agent";

// Installing and controlling software on a host.
pub const SW_INSTANCE_NO_BUILD_FOR_OS: &str = "sw_instance.no_build_for_os";
pub const SW_INSTANCE_STAGING_BROKE_OFF: &str = "sw_instance.staging_broke_off";
pub const SW_INSTANCE_INSTALL_BROKE_OFF: &str = "sw_instance.install_broke_off";
pub const SW_INSTANCE_STAGING_SILENT: &str = "sw_instance.staging_silent";
pub const SW_INSTANCE_INSTALL_SILENT: &str = "sw_instance.install_silent";
pub const SW_INSTANCE_STAGE_REFUSED: &str = "sw_instance.stage_refused";
pub const SW_INSTANCE_STAGING_FAILED: &str = "sw_instance.staging_failed";
pub const SW_INSTANCE_INSTALL_REFUSED: &str = "sw_instance.install_refused";
pub const SW_INSTANCE_INSTALL_UNCONFIRMED: &str = "sw_instance.install_unconfirmed";
pub const SW_INSTANCE_INSTALL_FAILED: &str = "sw_instance.install_failed";
pub const SW_INSTANCE_INSTALL_FAILED_UNEXPLAINED: &str = "sw_instance.install_failed_unexplained";
pub const SW_INSTANCE_NOTHING_REQUESTED: &str = "sw_instance.nothing_requested";
pub const SW_INSTANCE_NOTHING_STOPPED: &str = "sw_instance.nothing_stopped";
pub const SW_INSTANCE_NOTHING_INSTALLED: &str = "sw_instance.nothing_installed";
pub const SW_INSTANCE_CALL_REFUSED: &str = "sw_instance.call_refused";
pub const SW_INSTANCE_CONTROL_REFUSED: &str = "sw_instance.control_refused";
pub const SW_INSTANCE_CONTROL_REFUSED_UNEXPLAINED: &str = "sw_instance.control_refused_unexplained";
pub const SW_INSTANCE_FORCE_STOP_BOUND: &str = "sw_instance.force_stop_bound";
pub const SW_INSTANCE_FORCE_STOP_FAILED: &str = "sw_instance.force_stop_failed";
pub const SW_INSTANCE_FORCE_STOP_FAILED_UNEXPLAINED: &str =
    "sw_instance.force_stop_failed_unexplained";
pub const SW_INSTANCE_HOST_ADDRESS_SPACES: &str = "sw_instance.host_address_spaces";
pub const SW_INSTANCE_SERVICE_URL_SCHEME: &str = "sw_instance.service_url_scheme";
pub const SW_INSTANCE_CONSOLE_URL_SCHEME: &str = "sw_instance.console_url_scheme";
pub const SW_UPDATE_RETRY_NOT_FAILED: &str = "sw_update.retry_not_failed";
pub const SW_UPDATE_CANCEL_NOT_ALLOWED: &str = "sw_update.cancel_not_allowed";

// The software release catalogue.
pub const RELEASE_PINNED: &str = "release.pinned";
pub const RELEASE_NO_BUILD_FOR_OS: &str = "release.no_build_for_os";
pub const RELEASE_NO_BUILDS: &str = "release.no_builds";
pub const RELEASE_HASH_MISMATCH: &str = "release.hash_mismatch";
pub const RELEASE_SIGNATURE_INVALID: &str = "release.signature_invalid";

// Fleet installs and redundancy pairs.
pub const SW_INSTANCE_NOT_REGISTERED: &str = "sw_instance.not_registered";
pub const FLEET_PAIR_UNNAMEABLE: &str = "fleet_pair.unnameable";
pub const FLEET_PAIR_MAIN_PASSWORD_MASKED: &str = "fleet_pair.main_password_masked";
pub const FLEET_PAIR_BACKUP_PASSWORD_MASKED: &str = "fleet_pair.backup_password_masked";
pub const FLEET_PAIR_DATABASE_CHANGED: &str = "fleet_pair.database_changed";
pub const FLEET_PAIR_LEASE_HELD: &str = "fleet_pair.lease_held";
pub const FLEET_PAIR_USED_BY_SOLUTION: &str = "fleet_pair.used_by_solution";
pub const FLEET_PAIR_SETTINGS_REFUSED: &str = "fleet_pair.settings_refused";
pub const FLEET_PAIR_NO_INSTALLS: &str = "fleet_pair.no_installs";
/// The fleet of the pair's other host runs on settings beside which this one may not be
/// started. Params: `host`, `other`, `other_install`, `former` (`true`: the two are no pair
/// any more), `confirmable`, `by_report` (`true`: its agent reported so and does not answer
/// now), `last_records` (`other`: they are on `other`; `unknown`: nobody can tell; `here`: on
/// `host`, or it does not matter), `takes_over` (`true`: not `here`, so the one on `host` would
/// go on in the place of the one on `other` and may lack records of that one).
pub const FLEET_PAIR_OTHER_RUNNING: &str = "fleet_pair.other_running";
/// Nobody can say whether it runs. Params: as [`FLEET_PAIR_OTHER_RUNNING`]; with
/// `confirmable` = `true` the same request goes through once `confirmed_stopped` names
/// `other_install`: a person has seen that fleet stopped.
pub const FLEET_PAIR_OTHER_UNKNOWN: &str = "fleet_pair.other_unknown";
/// It is stopped, by its agent's word, and the one on `host` would go on in its place. Params:
/// as [`FLEET_PAIR_OTHER_UNKNOWN`], and confirmed as there.
pub const FLEET_PAIR_TAKES_OVER: &str = "fleet_pair.takes_over";
/// The one on `host` is not known to have the last records of the two, which have a database
/// each, and this action asks nobody. Params: as [`FLEET_PAIR_OTHER_RUNNING`]. A person starts
/// it instead and is asked.
pub const FLEET_PAIR_OTHER_HELD_LAST: &str = "fleet_pair.other_held_last";
/// Another install or start of the pair's fleets has not ended.
pub const FLEET_PAIR_UNDER_WAY: &str = "fleet_pair.under_way";

// Master data in use.
pub const EQUIPMENT_TYPE_SYSTEM_KEEPS_KIND: &str = "equipment_type.system_keeps_kind";
pub const EQUIPMENT_TYPE_SYSTEM_UNDELETABLE: &str = "equipment_type.system_undeletable";
pub const EQUIPMENT_TYPE_IN_USE: &str = "equipment_type.in_use";
pub const EQUIPMENT_PORTS_WIRED: &str = "equipment.ports_wired";
pub const EQUIPMENT_PORT_COMM_ID_TOO_LONG: &str = "equipment.port_comm_id_too_long";
pub const EQUIPMENT_PORT_PROTOCOL_MISSING: &str = "equipment.port_protocol_missing";
pub const EQUIPMENT_PORT_PROTOCOL_OTHER_ORGANIZATION: &str =
    "equipment.port_protocol_other_organization";
pub const EQUIPMENT_PORT_STAGE_OUT_OF_RANGE: &str = "equipment.port_stage_out_of_range";
pub const EQUIPMENT_KIND_MISMATCH: &str = "equipment.kind_mismatch";
pub const EQUIPMENT_PLACED: &str = "equipment.placed";
pub const EQUIPMENT_REAL_TO_GENERIC: &str = "equipment.real_to_generic";
pub const PAYLOAD_INSTANCE_REAL_TO_GENERIC: &str = "payload_instance.real_to_generic";
pub const ROBOT_INSTANCE_REAL_TO_GENERIC: &str = "robot_instance.real_to_generic";
pub const BATCH_SERIALS_TAKEN: &str = "batch.serials_taken";
pub const JOB_TEMPLATE_PINNED: &str = "job_template.pinned";
pub const JOB_TEMPLATE_ALREADY_HEAD: &str = "job_template.already_head";
pub const WORK_INSTRUCTION_PINNED: &str = "work_instruction.pinned";
pub const WORK_INSTRUCTION_ALREADY_HEAD: &str = "work_instruction.already_head";
pub const WORK_INSTRUCTION_SNAPSHOT_UNREADABLE: &str = "work_instruction.snapshot_unreadable";
pub const ORGANIZATION_REFERENCED: &str = "organization.referenced";
pub const PAYLOAD_INSTANCE_TYPE_NOT_TRACKED: &str = "payload_instance.type_not_tracked";
pub const PAYLOAD_INSTANCE_ALREADY_THIS_TYPE: &str = "payload_instance.already_this_type";
pub const PAYLOAD_INSTANCE_TARGET_NOT_TRACKED: &str = "payload_instance.target_not_tracked";
pub const PAYLOAD_INSTANCE_TYPE_CHANGES_BY_SWAP: &str = "payload_instance.type_changes_by_swap";
pub const PAYLOAD_INSTANCE_TRACKING_CHANGED: &str = "payload_instance.tracking_changed";
pub const PAYLOAD_TAG_IN_USE: &str = "payload_tag.in_use";
pub const PAYLOAD_COG_ABOVE_HEIGHT: &str = "payload.cog_above_height";
pub const PAYLOAD_TAGS_MISSING: &str = "payload.tags_missing";
pub const PAYLOAD_NAME_HELD_BY_LIVE: &str = "payload.name_held_by_live";
pub const PAYLOAD_SYSTEM_UNDELETABLE: &str = "payload.system_undeletable";
pub const PAYLOAD_IN_USE_BY_UNITS: &str = "payload.in_use_by_units";
pub const PAYLOAD_DECLARED_BY_SOLUTIONS: &str = "payload.declared_by_solutions";

// Robots and their models.
pub const ROBOT_INSTANCE_ALREADY_THIS_MODEL: &str = "robot_instance.already_this_model";
pub const ROBOT_INSTANCE_KIND_MISMATCH: &str = "robot_instance.kind_mismatch";
pub const ROBOT_INSTANCE_UPDATES_UNFINISHED: &str = "robot_instance.updates_unfinished";
/// A live or running solution's robot assignments name the robot. Params: `count`,
/// `names`.
pub const ROBOT_INSTANCE_ASSIGNED: &str = "robot_instance.assigned";
pub const ROBOT_INSTANCE_COUNTERS_REFUSED: &str = "robot_instance.counters_refused";
pub const ROBOT_MODEL_BODY_MASS_NOT_POSITIVE: &str = "robot_model.body_mass_not_positive";
pub const ROBOT_MODEL_SLOT_PAYLOADS_MISSING: &str = "robot_model.slot_payloads_missing";
pub const ROBOT_MODEL_SYSTEM_UNDELETABLE: &str = "robot_model.system_undeletable";
pub const ROBOT_MODEL_IN_USE: &str = "robot_model.in_use";
pub const ROBOT_MODEL_ASSIGNED: &str = "robot_model.assigned";
/// Settings a model may not set. The answer names each beside the code. Params:
/// `count`, `names`.
pub const ROBOT_MODEL_SETTINGS_REFUSED: &str = "robot_model.settings_refused";
/// A heading deviation no wider than the departure angle the model sets. Params:
/// `depart`, `least`, degrees.
pub const ROBOT_MODEL_HEADING_DEVIATION_WITHIN_DEPARTURE: &str =
    "robot_model.heading_deviation_within_departure";
pub const SETTINGS_PREFIX_TOO_LONG: &str = "settings.prefix_too_long";

// Protocols. `stage` is the stage number, or `branch · number` in a branch.
pub const PROTOCOL_MEDIUM_NONE_WITH_SIGNALS: &str = "protocol.medium_none_with_signals";
pub const PROTOCOL_RUN_TOO_LONG: &str = "protocol.run_too_long";
pub const PROTOCOL_STAGE_NAME_EMPTY: &str = "protocol.stage_name_empty";
pub const PROTOCOL_STAGE_EXPECT_ON_AND_OFF: &str = "protocol.stage_expect_on_and_off";
pub const PROTOCOL_ACTION_ORDER: &str = "protocol.action_order";
pub const PROTOCOL_TRANSFER_DONE_EARLY: &str = "protocol.transfer_done_early";
pub const PROTOCOL_MOVE_AND_CHARGE: &str = "protocol.move_and_charge";
pub const PROTOCOL_DISCONNECT_UNCONNECTED: &str = "protocol.disconnect_unconnected";
pub const PROTOCOL_TRANSFER_UNAWAITED: &str = "protocol.transfer_unawaited";
pub const PROTOCOL_CHARGE_LEFT_CONNECTED: &str = "protocol.charge_left_connected";
pub const PROTOCOL_CHARGE_NEEDS_CHARGING_ROLE: &str = "protocol.charge_needs_charging_role";
pub const PROTOCOL_SHARED_STAGE_ACTION: &str = "protocol.shared_stage_action";
pub const PROTOCOL_NEEDS_MATERIAL_ROLE: &str = "protocol.needs_material_role";
pub const PROTOCOL_BRANCH_NO_CONDITION: &str = "protocol.branch_no_condition";
pub const PROTOCOL_BRANCH_NO_STAGES: &str = "protocol.branch_no_stages";
pub const PROTOCOL_BRANCH_FIRST_STAGE_EXPECT: &str = "protocol.branch_first_stage_expect";
pub const PROTOCOL_BRANCH_MATERIAL_UNNAMED: &str = "protocol.branch_material_unnamed";
pub const PROTOCOL_BRANCH_CONDITION_REPEATED: &str = "protocol.branch_condition_repeated";
pub const PROTOCOL_SIGNAL_NAME_EMPTY: &str = "protocol.signal_name_empty";
pub const PROTOCOL_SIGNAL_BIT_TAKEN: &str = "protocol.signal_bit_taken";
pub const PROTOCOL_SIGNAL_NAME_DUPLICATE: &str = "protocol.signal_name_duplicate";
pub const PROTOCOL_SIGNAL_ROLE_TAKEN: &str = "protocol.signal_role_taken";
pub const PROTOCOL_ROBOT_ROLE_NOT_ERROR: &str = "protocol.robot_role_not_error";
pub const PROTOCOL_ROLE_NEEDS_STATE_MIRROR: &str = "protocol.role_needs_state_mirror";
pub const PROTOCOL_ROLE_NEEDS_FAULT: &str = "protocol.role_needs_fault";
pub const PROTOCOL_DOOR_DOES_MORE: &str = "protocol.door_does_more";
pub const PROTOCOL_DOOR_NEEDS_ONE_PASS: &str = "protocol.door_needs_one_pass";
pub const PROTOCOL_PASS_ONLY_FOR_DOOR: &str = "protocol.pass_only_for_door";
pub const PROTOCOL_STANDARD_READONLY: &str = "protocol.standard_readonly";
pub const PROTOCOL_STANDARD_UNDELETABLE: &str = "protocol.standard_undeletable";
pub const PROTOCOL_ALREADY_HEAD: &str = "protocol.already_head";
pub const PROTOCOL_REFERENCED: &str = "protocol.referenced";

// Backgrounds: drawing import and versions.
pub const BACKGROUND_DXF_UNREADABLE: &str = "background.dxf_unreadable";
pub const BACKGROUND_DRAWING_EMPTY: &str = "background.drawing_empty";
pub const BACKGROUND_IMAGE_UNREADABLE: &str = "background.image_unreadable";
pub const BACKGROUND_IMAGE_EMPTY: &str = "background.image_empty";
pub const BACKGROUND_STAGED_IMPORT_GONE: &str = "background.staged_import_gone";
pub const BACKGROUND_SOURCE_MISSING: &str = "background.source_missing";
pub const BACKGROUND_DUPLICATE_PUBLISH: &str = "background.duplicate_publish";
pub const BACKGROUND_VERSION_PINNED: &str = "background.version_pinned";
pub const BACKGROUND_NEWEST_IN_USE: &str = "background.newest_in_use";
pub const BACKGROUND_ASSETS_MISSING: &str = "background.assets_missing";
pub const BACKGROUND_ALREADY_NEWEST: &str = "background.already_newest";
pub const BACKGROUND_NOTHING_TO_RENDER: &str = "background.nothing_to_render";
pub const BACKGROUND_REFERENCED: &str = "background.referenced";

// The layout (overlay).
pub const OVERLAY_LIVE_SOLUTION: &str = "overlay.live_solution";
pub const OVERLAY_RETIRED_SOLUTION: &str = "overlay.retired_solution";
pub const OVERLAY_WAIT_MODELS_ON_OTHER_ZONE: &str = "overlay.wait_models_on_other_zone";
pub const OVERLAY_COMM_ID_TOO_LONG: &str = "overlay.comm_id_too_long";
pub const OVERLAY_CURVE_INVALID: &str = "overlay.curve_invalid";
pub const OVERLAY_CURVE_DETACHED: &str = "overlay.curve_detached";
pub const OVERLAY_CURVE_CROSSES_ITSELF: &str = "overlay.curve_crosses_itself";
pub const OVERLAY_UNIT_NOT_REGISTERED: &str = "overlay.unit_not_registered";

// Solutions and their operation.
pub const SOLUTION_LIVE_OWNS_NO_SIMULATORS: &str = "solution.live_owns_no_simulators";
pub const SOLUTION_LIVE_GATE_ON_RECORD: &str = "solution.live_gate_on_record";
pub const SOLUTION_FLEET_ADDRESS_UNKNOWN: &str = "solution.fleet_address_unknown";
pub const SOLUTION_ORDER_SIM_ADDRESS_UNKNOWN: &str = "solution.order_sim_address_unknown";
pub const SOLUTION_MAP_VERSION_NOT_PUBLISHED: &str = "solution.map_version_not_published";
pub const SOLUTION_STOP_BEFORE_FLEET_CHANGE: &str = "solution.stop_before_fleet_change";
pub const SOLUTION_LIVE_DEFINITION_FROZEN: &str = "solution.live_definition_frozen";
pub const SOLUTION_RETIRED_READ_ONLY: &str = "solution.retired_read_only";
pub const SOLUTION_PROFILE_FROZEN: &str = "solution.profile_frozen";
pub const SOLUTION_ASSIGNMENT_NOT_INSTANCE: &str = "solution.assignment_not_instance";
pub const SOLUTION_ASSIGNMENT_OTHER_MODEL: &str = "solution.assignment_other_model";
pub const SOLUTION_NOT_RUNNING_NO_SYNC: &str = "solution.not_running_no_sync";
pub const SOLUTION_FLEET_SYNC_FAILED: &str = "solution.fleet_sync_failed";
pub const SOLUTION_NO_FLEET_CONFIGURED: &str = "solution.no_fleet_configured";
pub const SOLUTION_NOT_IN_SIMULATION_NO_SYNC: &str = "solution.not_in_simulation_no_sync";
pub const SOLUTION_NO_ORDER_SIMULATOR_CONFIGURED: &str = "solution.no_order_simulator_configured";
pub const SOLUTION_ORDER_SIM_SYNC_FAILED: &str = "solution.order_sim_sync_failed";
pub const SOLUTION_DELETE_RUNNING: &str = "solution.delete_running";
pub const SOLUTION_DELETE_LIVE: &str = "solution.delete_live";
pub const SOLUTION_ALREADY_RUNNING: &str = "solution.already_running";
pub const SOLUTION_RETIRED_CANNOT_START: &str = "solution.retired_cannot_start";
pub const SOLUTION_LIVE_PROFILE_NEEDS_PROMOTION: &str = "solution.live_profile_needs_promotion";
pub const SOLUTION_STARTED_FLEET_FAILED: &str = "solution.started_fleet_failed";
pub const SOLUTION_STARTED_SCENARIO_FAILED: &str = "solution.started_scenario_failed";
pub const SOLUTION_STOPPING_SCENARIO_FAILED: &str = "solution.stopping_scenario_failed";
pub const SOLUTION_NOT_STOPPING: &str = "solution.not_stopping";
pub const SOLUTION_PROFILE_CHANGE_WHILE_ACTIVE: &str = "solution.profile_change_while_active";
pub const SOLUTION_ALREADY_LIVE: &str = "solution.already_live";
pub const SOLUTION_RUNNING_BEFORE_PROMOTE: &str = "solution.running_before_promote";
pub const SOLUTION_CURRENT_LIVE_RUNNING: &str = "solution.current_live_running";
pub const SOLUTION_POLICY_UNKNOWN_KEYS: &str = "solution.policy_unknown_keys";
pub const SOLUTION_POLICY_OUT_OF_RANGE: &str = "solution.policy_out_of_range";
pub const SOLUTION_POLICY_LOW_SOC_NOT_BELOW_TARGET: &str =
    "solution.policy_low_soc_not_below_target";
pub const SOLUTION_POLICY_INVALID: &str = "solution.policy_invalid";

// Operational overrides on a live site.
pub const OVERRIDE_ROBOT_UNKNOWN: &str = "override.robot_unknown";
pub const OVERRIDE_LIVE_ONLY: &str = "override.live_only";
pub const OVERRIDE_FLEET_STATE_UNKNOWN: &str = "override.fleet_state_unknown";

/// Every code above: the ones an error answers with.
pub const ERRORS: &[&str] = &[
    LIVE_NEEDS_WORLD_PACK,
    ROLLBACK_PACK_MISSING,
    ROLLBACK_PACK_MISMATCH,
    CHANGED_WHILE_PROMOTING,
    SIMULATION_NOT_DRAFT,
    SIMULATORS_MISSING,
    ORDER_SIMULATOR_MISSING,
    ROBOT_SIMULATOR_MISSING,
    RESOURCE_NOT_FOUND,
    RESOURCE_CHANGED,
    RECORD_DUPLICATE,
    RECORD_REFERENCE_INVALID,
    RECORD_CHECK_VIOLATED,
    EQUIPMENT_TYPE_NAME_TAKEN,
    ORGANIZATION_CODE_TAKEN,
    ORGANIZATION_NAME_TAKEN,
    PAYLOAD_TAG_NAME_TAKEN,
    PAYLOAD_NAME_TAKEN,
    PROTOCOL_NAME_TAKEN,
    PAYLOAD_INSTANCE_SERIAL_TAKEN,
    ROBOT_INSTANCE_SERIAL_TAKEN,
    SW_PACKAGE_NAME_TAKEN,
    RELEASE_VERSION_TAKEN,
    RELEASE_OS_REGISTERED,
    RELEASE_BUILD_REGISTERED,
    USER_USERNAME_TAKEN,
    SW_INSTANCE_AGENT_REGISTERED,
    SW_INSTANCE_DUPLICATE_ON_HOST,
    FLEET_PAIR_NAME_TAKEN,
    FLEET_PAIR_INSTALL_PAIRED,
    SOLUTION_LIVE_EXISTS,
    SIMULATION_JOB_ALREADY_ACTIVE,
    RELEASE_INSTALLED,
    SW_PACKAGE_HAS_RELEASES,
    SW_INSTANCE_HOSTS_INSTALLS,
    SW_INSTANCE_USED_BY_SOLUTION,
    SW_INSTANCE_IN_FLEET_PAIR,
    EQUIPMENT_HAS_INSTALL,
    ROBOT_INSTANCE_HAS_INSTALL,
    AUTH_INVALID_CREDENTIALS,
    AUTH_USER_GONE,
    AUTH_ACCOUNT_DISABLED,
    AUTH_AWAITING_ACTIVATION,
    AUTH_SIGNUPS_FULL,
    ACCOUNT_LOCKED,
    ACCOUNT_LOCKED_AFTER_FAILURES,
    USER_USERNAME_RESERVED,
    USER_USERNAME_INVALID,
    USER_AWAITING_ACTIVATION,
    USER_NOT_AWAITING_ACTIVATION,
    USER_PASSWORD_TOO_SHORT,
    USER_PASSWORD_TOO_LONG,
    USER_LOCK_SELF,
    USER_DELETE_SELF,
    USER_LAST_ADMINISTRATOR_ROLE,
    USER_LAST_ADMINISTRATOR_DELETE,
    PERMISSION_USER_MANAGEMENT,
    PERMISSION_ASSIGN_ROLE,
    PERMISSION_EDIT_ACCOUNT,
    PERMISSION_SET_PASSWORD,
    PERMISSION_LOCK_ACCOUNT,
    PERMISSION_DELETE_ACCOUNT,
    PERMISSION_PROMOTION,
    PERMISSION_SOFTWARE_INSTALL,
    PERMISSION_SOFTWARE_REGISTER,
    PERMISSION_FORCE_STOP,
    PERMISSION_MASTER_WRITE,
    PERMISSION_CONFIRM_STOP,
    PERMISSION_SOLUTION_OPERATE,
    PERMISSION_OVERRIDE_WRITE,
    PERMISSION_SIMULATION,
    PERMISSION_PART_REPLACEMENT,
    PERMISSION_FACTORY_BASELINE,
    PERMISSION_COUNTERS_RESTORE,
    AGENT_NO_SCAN_TARGET,
    AGENT_SCAN_TARGET_INVALID,
    AGENT_CLONED,
    AGENT_NO_BUILD_FOR_OS,
    AGENT_ENROLLED_HERE_BEFORE,
    AGENT_ENROLLED_ELSEWHERE,
    AGENT_UNADDRESSABLE,
    AGENT_UNREACHABLE,
    AGENT_DESCRIBE_REFUSED,
    AGENT_CLONED_IDENTITY,
    AGENT_ALREADY_THIS_ROW,
    AGENT_IDENTITY_TAKEN,
    AGENT_ROW_NOT_HOST_AGENT,
    AGENT_OTHER_OS,
    SW_INSTANCE_NO_HOST_AGENT,
    SW_INSTANCE_NO_BUILD_FOR_OS,
    SW_INSTANCE_STAGING_BROKE_OFF,
    SW_INSTANCE_INSTALL_BROKE_OFF,
    SW_INSTANCE_STAGING_SILENT,
    SW_INSTANCE_INSTALL_SILENT,
    SW_INSTANCE_STAGE_REFUSED,
    SW_INSTANCE_STAGING_FAILED,
    SW_INSTANCE_INSTALL_REFUSED,
    SW_INSTANCE_INSTALL_UNCONFIRMED,
    SW_INSTANCE_INSTALL_FAILED,
    SW_INSTANCE_INSTALL_FAILED_UNEXPLAINED,
    SW_INSTANCE_NOTHING_REQUESTED,
    SW_INSTANCE_NOTHING_STOPPED,
    SW_INSTANCE_NOTHING_INSTALLED,
    SW_INSTANCE_CALL_REFUSED,
    SW_INSTANCE_CONTROL_REFUSED,
    SW_INSTANCE_CONTROL_REFUSED_UNEXPLAINED,
    SW_INSTANCE_FORCE_STOP_BOUND,
    SW_INSTANCE_FORCE_STOP_FAILED,
    SW_INSTANCE_FORCE_STOP_FAILED_UNEXPLAINED,
    SW_INSTANCE_HOST_ADDRESS_SPACES,
    SW_INSTANCE_SERVICE_URL_SCHEME,
    SW_INSTANCE_CONSOLE_URL_SCHEME,
    SW_UPDATE_RETRY_NOT_FAILED,
    SW_UPDATE_CANCEL_NOT_ALLOWED,
    RELEASE_PINNED,
    RELEASE_NO_BUILD_FOR_OS,
    RELEASE_NO_BUILDS,
    RELEASE_HASH_MISMATCH,
    RELEASE_SIGNATURE_INVALID,
    SW_INSTANCE_NOT_REGISTERED,
    FLEET_PAIR_UNNAMEABLE,
    FLEET_PAIR_MAIN_PASSWORD_MASKED,
    FLEET_PAIR_BACKUP_PASSWORD_MASKED,
    FLEET_PAIR_DATABASE_CHANGED,
    FLEET_PAIR_LEASE_HELD,
    FLEET_PAIR_USED_BY_SOLUTION,
    FLEET_PAIR_SETTINGS_REFUSED,
    FLEET_PAIR_NO_INSTALLS,
    FLEET_PAIR_OTHER_RUNNING,
    FLEET_PAIR_OTHER_UNKNOWN,
    FLEET_PAIR_TAKES_OVER,
    FLEET_PAIR_OTHER_HELD_LAST,
    FLEET_PAIR_UNDER_WAY,
    EQUIPMENT_TYPE_SYSTEM_KEEPS_KIND,
    EQUIPMENT_TYPE_SYSTEM_UNDELETABLE,
    EQUIPMENT_TYPE_IN_USE,
    EQUIPMENT_PORTS_WIRED,
    EQUIPMENT_PORT_COMM_ID_TOO_LONG,
    EQUIPMENT_PORT_PROTOCOL_MISSING,
    EQUIPMENT_PORT_PROTOCOL_OTHER_ORGANIZATION,
    EQUIPMENT_PORT_STAGE_OUT_OF_RANGE,
    EQUIPMENT_KIND_MISMATCH,
    EQUIPMENT_PLACED,
    EQUIPMENT_REAL_TO_GENERIC,
    PAYLOAD_INSTANCE_REAL_TO_GENERIC,
    ROBOT_INSTANCE_REAL_TO_GENERIC,
    BATCH_SERIALS_TAKEN,
    JOB_TEMPLATE_PINNED,
    JOB_TEMPLATE_ALREADY_HEAD,
    WORK_INSTRUCTION_PINNED,
    WORK_INSTRUCTION_ALREADY_HEAD,
    WORK_INSTRUCTION_SNAPSHOT_UNREADABLE,
    ORGANIZATION_REFERENCED,
    PAYLOAD_INSTANCE_TYPE_NOT_TRACKED,
    PAYLOAD_INSTANCE_ALREADY_THIS_TYPE,
    PAYLOAD_INSTANCE_TARGET_NOT_TRACKED,
    PAYLOAD_INSTANCE_TYPE_CHANGES_BY_SWAP,
    PAYLOAD_INSTANCE_TRACKING_CHANGED,
    PAYLOAD_TAG_IN_USE,
    PAYLOAD_COG_ABOVE_HEIGHT,
    PAYLOAD_TAGS_MISSING,
    PAYLOAD_NAME_HELD_BY_LIVE,
    PAYLOAD_SYSTEM_UNDELETABLE,
    PAYLOAD_IN_USE_BY_UNITS,
    PAYLOAD_DECLARED_BY_SOLUTIONS,
    ROBOT_INSTANCE_ALREADY_THIS_MODEL,
    ROBOT_INSTANCE_KIND_MISMATCH,
    ROBOT_INSTANCE_UPDATES_UNFINISHED,
    ROBOT_INSTANCE_ASSIGNED,
    ROBOT_INSTANCE_COUNTERS_REFUSED,
    ROBOT_MODEL_BODY_MASS_NOT_POSITIVE,
    ROBOT_MODEL_SLOT_PAYLOADS_MISSING,
    ROBOT_MODEL_SYSTEM_UNDELETABLE,
    ROBOT_MODEL_IN_USE,
    ROBOT_MODEL_ASSIGNED,
    ROBOT_MODEL_SETTINGS_REFUSED,
    ROBOT_MODEL_HEADING_DEVIATION_WITHIN_DEPARTURE,
    SETTINGS_PREFIX_TOO_LONG,
    PROTOCOL_MEDIUM_NONE_WITH_SIGNALS,
    PROTOCOL_RUN_TOO_LONG,
    PROTOCOL_STAGE_NAME_EMPTY,
    PROTOCOL_STAGE_EXPECT_ON_AND_OFF,
    PROTOCOL_ACTION_ORDER,
    PROTOCOL_TRANSFER_DONE_EARLY,
    PROTOCOL_MOVE_AND_CHARGE,
    PROTOCOL_DISCONNECT_UNCONNECTED,
    PROTOCOL_TRANSFER_UNAWAITED,
    PROTOCOL_CHARGE_LEFT_CONNECTED,
    PROTOCOL_CHARGE_NEEDS_CHARGING_ROLE,
    PROTOCOL_SHARED_STAGE_ACTION,
    PROTOCOL_NEEDS_MATERIAL_ROLE,
    PROTOCOL_BRANCH_NO_CONDITION,
    PROTOCOL_BRANCH_NO_STAGES,
    PROTOCOL_BRANCH_FIRST_STAGE_EXPECT,
    PROTOCOL_BRANCH_MATERIAL_UNNAMED,
    PROTOCOL_BRANCH_CONDITION_REPEATED,
    PROTOCOL_SIGNAL_NAME_EMPTY,
    PROTOCOL_SIGNAL_BIT_TAKEN,
    PROTOCOL_SIGNAL_NAME_DUPLICATE,
    PROTOCOL_SIGNAL_ROLE_TAKEN,
    PROTOCOL_ROBOT_ROLE_NOT_ERROR,
    PROTOCOL_ROLE_NEEDS_STATE_MIRROR,
    PROTOCOL_ROLE_NEEDS_FAULT,
    PROTOCOL_DOOR_DOES_MORE,
    PROTOCOL_DOOR_NEEDS_ONE_PASS,
    PROTOCOL_PASS_ONLY_FOR_DOOR,
    PROTOCOL_STANDARD_READONLY,
    PROTOCOL_STANDARD_UNDELETABLE,
    PROTOCOL_ALREADY_HEAD,
    PROTOCOL_REFERENCED,
    BACKGROUND_DXF_UNREADABLE,
    BACKGROUND_DRAWING_EMPTY,
    BACKGROUND_IMAGE_UNREADABLE,
    BACKGROUND_IMAGE_EMPTY,
    BACKGROUND_STAGED_IMPORT_GONE,
    BACKGROUND_SOURCE_MISSING,
    BACKGROUND_DUPLICATE_PUBLISH,
    BACKGROUND_VERSION_PINNED,
    BACKGROUND_NEWEST_IN_USE,
    BACKGROUND_ASSETS_MISSING,
    BACKGROUND_ALREADY_NEWEST,
    BACKGROUND_NOTHING_TO_RENDER,
    BACKGROUND_REFERENCED,
    OVERLAY_LIVE_SOLUTION,
    OVERLAY_RETIRED_SOLUTION,
    OVERLAY_WAIT_MODELS_ON_OTHER_ZONE,
    OVERLAY_COMM_ID_TOO_LONG,
    OVERLAY_CURVE_INVALID,
    OVERLAY_CURVE_DETACHED,
    OVERLAY_CURVE_CROSSES_ITSELF,
    OVERLAY_UNIT_NOT_REGISTERED,
    SOLUTION_LIVE_OWNS_NO_SIMULATORS,
    SOLUTION_LIVE_GATE_ON_RECORD,
    SOLUTION_FLEET_ADDRESS_UNKNOWN,
    SOLUTION_ORDER_SIM_ADDRESS_UNKNOWN,
    SOLUTION_MAP_VERSION_NOT_PUBLISHED,
    SOLUTION_STOP_BEFORE_FLEET_CHANGE,
    SOLUTION_LIVE_DEFINITION_FROZEN,
    SOLUTION_RETIRED_READ_ONLY,
    SOLUTION_PROFILE_FROZEN,
    SOLUTION_ASSIGNMENT_NOT_INSTANCE,
    SOLUTION_ASSIGNMENT_OTHER_MODEL,
    SOLUTION_NOT_RUNNING_NO_SYNC,
    SOLUTION_FLEET_SYNC_FAILED,
    SOLUTION_NO_FLEET_CONFIGURED,
    SOLUTION_NOT_IN_SIMULATION_NO_SYNC,
    SOLUTION_NO_ORDER_SIMULATOR_CONFIGURED,
    SOLUTION_ORDER_SIM_SYNC_FAILED,
    SOLUTION_DELETE_RUNNING,
    SOLUTION_DELETE_LIVE,
    SOLUTION_ALREADY_RUNNING,
    SOLUTION_RETIRED_CANNOT_START,
    SOLUTION_LIVE_PROFILE_NEEDS_PROMOTION,
    SOLUTION_STARTED_FLEET_FAILED,
    SOLUTION_STARTED_SCENARIO_FAILED,
    SOLUTION_STOPPING_SCENARIO_FAILED,
    SOLUTION_NOT_STOPPING,
    SOLUTION_PROFILE_CHANGE_WHILE_ACTIVE,
    SOLUTION_ALREADY_LIVE,
    SOLUTION_RUNNING_BEFORE_PROMOTE,
    SOLUTION_CURRENT_LIVE_RUNNING,
    SOLUTION_POLICY_UNKNOWN_KEYS,
    SOLUTION_POLICY_OUT_OF_RANGE,
    SOLUTION_POLICY_LOW_SOC_NOT_BELOW_TARGET,
    SOLUTION_POLICY_INVALID,
    OVERRIDE_ROBOT_UNKNOWN,
    OVERRIDE_LIVE_ONLY,
    OVERRIDE_FLEET_STATE_UNKNOWN,
];

/// A message: its code, the values it names and its English sentence. A verdict
/// takes one as its reason; among another message's values it is worded the same
/// way and set inside that message, `text` standing in for an unknown code.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    pub code: &'static str,
    pub params: Value,
    pub text: String,
}

impl Message {
    #[must_use]
    pub fn new(code: &'static str, params: Value, text: impl Into<String>) -> Self {
        Self {
            code,
            params,
            text: text.into(),
        }
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// An entry of a list a message names: a name or other text no language changes,
/// or a message of its own where the entry says it in words.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Item {
    Name(String),
    Message(Message),
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => f.write_str(name),
            Self::Message(message) => message.fmt(f),
        }
    }
}

impl From<String> for Item {
    fn from(name: String) -> Self {
        Self::Name(name)
    }
}

impl From<&str> for Item {
    fn from(name: &str) -> Self {
        Self::Name(name.to_owned())
    }
}

impl From<Message> for Item {
    fn from(message: Message) -> Self {
        Self::Message(message)
    }
}

/// How many entries of a list a message names before it only counts the rest.
const IDS_SHOWN: usize = 5;

/// A list as a message carries it and as its English sentence reads it.
#[derive(Debug, Clone)]
pub struct Listed {
    /// The first entries, then the count of the rest where there are more.
    pub value: Vec<Item>,
    /// The same entries as an English run.
    pub text: String,
}

/// Cuts `items` to what a message names. The message's own `count` is the
/// caller's: always the whole number.
#[must_use]
pub fn listed<T: Clone + Into<Item>>(items: &[T]) -> Listed {
    let mut value: Vec<Item> = items
        .iter()
        .take(IDS_SHOWN)
        .cloned()
        .map(Into::into)
        .collect();
    if items.len() > IDS_SHOWN {
        let rest = items.len() - IDS_SHOWN;
        value.push(Item::Message(Message::new(
            detail_codes::AND_MORE,
            json!({ "count": rest }),
            format!("and {rest} more"),
        )));
    }
    let text = value
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    Listed { value, text }
}

/// A live solution names no main fleet install.
pub const FLEET_MISSING: &str = "fleet_missing";
/// The chosen install is another background's live fleet. Params: `solution`,
/// `background`, `host`.
pub const FLEET_LIVE_RESERVED: &str = "fleet_live_reserved";
/// Another solution runs on the chosen install. Params: `solution`, `install`,
/// `stopping`.
pub const FLEET_SERVING: &str = "fleet_serving";
/// Both installs of a pair are on one host. Params: `host`.
pub const FLEET_SAME_HOST: &str = "fleet_same_host";
/// The install is another solution's single fleet.
pub const FLEET_USED_ALONE: &str = "fleet_used_alone";
/// The install belongs to a pair and cannot serve alone.
pub const FLEET_IN_PAIR_ALONE: &str = "fleet_in_pair_alone";
/// The install belongs to another pair.
pub const FLEET_IN_OTHER_PAIR: &str = "fleet_in_other_pair";
/// The pair's main is the other install. Params: `install`.
pub const FLEET_PAIR_MAIN: &str = "fleet_pair_main";
/// The solution's fleet takes no operating change yet.
pub const FLEET_NOT_READY: &str = "fleet_not_ready";
/// The robot does not carry counters writes.
pub const ROBOT_COUNTERS_UNSUPPORTED: &str = "robot_counters_unsupported";
/// No running solution holds the robot.
pub const ROBOT_COUNTERS_NO_FLEET: &str = "robot_counters_no_fleet";
/// The robot is not heard now.
pub const ROBOT_COUNTERS_NOT_CONNECTED: &str = "robot_counters_not_connected";
/// No earlier counters are kept to restore.
pub const ROBOT_COUNTERS_NO_COPY: &str = "robot_counters_no_copy";
/// The kept counters cannot be put on this robot.
pub const ROBOT_COUNTERS_NOT_RESTORABLE: &str = "robot_counters_not_restorable";
/// The robot's software takes no restore.
pub const ROBOT_COUNTERS_RESTORE_TARGET_UNSUPPORTED: &str =
    "robot_counters_restore_target_unsupported";
/// The restored copy lacked rows that arrived late.
pub const ROBOT_COUNTERS_COPY_STALE: &str = "robot_counters_copy_stale";
/// The robot wrote, and the record would not take its row. Params: `reason`.
pub const ROBOT_COUNTERS_ROW_REFUSED: &str = "robot_counters_row_refused";
/// The robot reported that the write failed part way.
pub const ROBOT_COUNTERS_FAILED: &str = "robot_counters_failed";
/// The robot answered for another write.
pub const ROBOT_COUNTERS_ANSWER_MISMATCH: &str = "robot_counters_answer_mismatch";
/// The request was made under the old restore contract.
pub const ROBOT_COUNTERS_REQUEST_OUTDATED: &str = "robot_counters_request_outdated";
/// Another controller than the one asked answered.
pub const ROBOT_COUNTERS_WRONG_CONTROLLER: &str = "robot_counters_wrong_controller";

/// The codes above that only the view asking words, in the terms of its own fields,
/// so none is under `server`.
pub const VIEW_WORDED: &[&str] = &[
    FLEET_MISSING,
    FLEET_LIVE_RESERVED,
    FLEET_SERVING,
    FLEET_SAME_HOST,
    FLEET_USED_ALONE,
    FLEET_IN_PAIR_ALONE,
    FLEET_IN_OTHER_PAIR,
    FLEET_PAIR_MAIN,
    FLEET_NOT_READY,
    ROBOT_COUNTERS_UNSUPPORTED,
    ROBOT_COUNTERS_NO_FLEET,
    ROBOT_COUNTERS_NOT_CONNECTED,
    ROBOT_COUNTERS_NO_COPY,
    ROBOT_COUNTERS_NOT_RESTORABLE,
    ROBOT_COUNTERS_RESTORE_TARGET_UNSUPPORTED,
    ROBOT_COUNTERS_COPY_STALE,
    ROBOT_COUNTERS_ROW_REFUSED,
    ROBOT_COUNTERS_FAILED,
    ROBOT_COUNTERS_ANSWER_MISMATCH,
    ROBOT_COUNTERS_REQUEST_OUTDATED,
    ROBOT_COUNTERS_WRONG_CONTROLLER,
];

/// Every code this server answers with, exported as a schema. A `reason_code` outside
/// it comes from the managed software a request was passed to.
pub struct MessageCode;

impl utoipa::PartialSchema for MessageCode {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(Type::String)
            .description(Some(
                "The code of a message worded in the operator's language. See ADR-076.",
            ))
            .enum_values(Some(
                ERRORS
                    .iter()
                    .chain(VIEW_WORDED)
                    .chain(detail_codes::ALL)
                    .copied(),
            ))
            .into()
    }
}

impl utoipa::ToSchema for MessageCode {}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    /// What this server words for a person is a code and an English sentence, so
    /// no Korean stands in its code outside comments and tests.
    #[test]
    fn production_code_holds_no_korean() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        let mut test_modules = Vec::new();
        let mut found = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).expect("source");
            let (code, modules) = production_code(&text);
            let dir = file.parent().expect("a file has a directory");
            test_modules.extend(modules.iter().map(|name| dir.join(format!("{name}.rs"))));
            let name = file
                .strip_prefix(&src)
                .expect("under src")
                .to_string_lossy()
                .replace('\\', "/");
            for (number, line) in code.lines().enumerate() {
                if line.chars().any(is_korean) {
                    let at = format!("{name}:{} {}", number + 1, line.trim());
                    found.push((file.clone(), at));
                }
            }
        }
        let found: Vec<String> = found
            .into_iter()
            .filter(|(file, _)| !test_modules.contains(file))
            .map(|(_, line)| line)
            .collect();
        assert!(
            found.is_empty(),
            "{} line(s) of Korean in production code:\n{}",
            found.len(),
            found.join("\n")
        );
    }

    #[test]
    fn the_scan_reads_strings_and_leaves_comments_and_tests_out() {
        let source = [
            "// 주석",
            "/* 블록 /* 중첩 */ */",
            "const A: &str = \"가 // {\";",
            "#[cfg(test)]",
            "mod tests;",
            "#[cfg(test)]",
            "mod inline { const B: char = '{'; const C: &str = \"나}\"; }",
            "const D: &str = r#\"다\"#;",
        ]
        .join("\n");
        let (code, modules) = production_code(&source);
        let korean: String = code.chars().filter(|c| is_korean(*c)).collect();
        assert_eq!(korean, "가다");
        assert_eq!(modules, ["tests"]);
    }

    fn is_korean(c: char) -> bool {
        matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7A3}')
    }

    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("source directory") {
            let path = entry.expect("source entry").path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// `src` with its comments and `#[cfg(test)]` items blanked, line numbers
    /// kept, and the names of the modules it declares for tests only.
    fn production_code(src: &str) -> (String, Vec<String>) {
        let chars: Vec<char> = src.chars().collect();
        // `code` keeps string literals; `shape` blanks them too, so a brace or a
        // semicolon inside one does not close an item.
        let mut code = chars.clone();
        let mut shape = chars.clone();
        let mut i = 0;
        while i < chars.len() {
            let (end, comment) = token(&chars, i);
            if comment {
                blank(&mut code[i..end]);
            }
            if end > i + 1 {
                blank(&mut shape[i..end]);
            }
            i = end;
        }
        let gate: Vec<char> = "#[cfg(test)]".chars().collect();
        let mut modules = Vec::new();
        for start in 0..shape.len() {
            if !shape[start..].starts_with(&gate) {
                continue;
            }
            let mut depth = 0;
            let mut end = start + gate.len();
            while end < shape.len() {
                match shape[end] {
                    '{' | '(' | '[' => depth += 1,
                    '}' | ')' | ']' => {
                        depth -= 1;
                        if depth == 0 && shape[end] == '}' {
                            break;
                        }
                    }
                    ';' if depth == 0 => {
                        let item: String = shape[start + gate.len()..end].iter().collect();
                        let mut words = item.split_whitespace().rev();
                        if let (Some(name), Some("mod")) = (words.next(), words.next()) {
                            modules.push(name.to_owned());
                        }
                        break;
                    }
                    _ => {}
                }
                end += 1;
            }
            let end = (end + 1).min(code.len());
            blank(&mut code[start..end]);
        }
        (code.into_iter().collect(), modules)
    }

    /// Where the token at `start` ends, and whether it is a comment: a comment,
    /// a string or char literal, or else the one char.
    fn token(chars: &[char], start: usize) -> (usize, bool) {
        let at = |i: usize| chars.get(i).copied().unwrap_or('\0');
        let hashes = chars[start + 1..].iter().take_while(|&&c| c == '#').count();
        let mut i = start + 1;
        let mut comment = false;
        if at(start) == 'r' && at(start + 1 + hashes) == '"' {
            i = start + hashes + 2;
            while i < chars.len() && !(at(i) == '"' && (1..=hashes).all(|n| at(i + n) == '#')) {
                i += 1;
            }
            i += hashes + 1;
        } else if at(start) == '"'
            || (at(start) == '\'' && (at(start + 1) == '\\' || at(start + 2) == '\''))
        {
            while i < chars.len() && at(i) != at(start) {
                i += if at(i) == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if at(start) == '/' && at(start + 1) == '/' {
            comment = true;
            while i < chars.len() && at(i) != '\n' {
                i += 1;
            }
        } else if at(start) == '/' && at(start + 1) == '*' {
            comment = true;
            let mut depth = 1;
            i = start + 2;
            while i < chars.len() && depth > 0 {
                if at(i) == '/' && at(i + 1) == '*' {
                    depth += 1;
                    i += 2;
                } else if at(i) == '*' && at(i + 1) == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
        (i.min(chars.len()), comment)
    }

    fn blank(chars: &mut [char]) {
        for c in chars {
            if *c != '\n' {
                *c = ' ';
            }
        }
    }

    #[test]
    fn a_long_list_names_its_first_entries_and_counts_the_rest() {
        let short = listed(&["a", "b", "c", "d", "e"]);
        assert_eq!(json!(short.value), json!(["a", "b", "c", "d", "e"]));
        let long = listed(&["a", "b", "c", "d", "e", "f", "g"]);
        assert_eq!(long.text, "a, b, c, d, e, and 2 more");
        assert_eq!(
            json!(long.value),
            json!(["a", "b", "c", "d", "e",
                { "code": "gate.and_more", "params": { "count": 2 }, "text": "and 2 more" }])
        );
    }

    /// A code no source names is a sentence the console keeps for nothing, and a
    /// constant missing from [`ERRORS`] is one it never words.
    #[test]
    fn every_error_code_is_listed_and_used() {
        let declared: Vec<(&str, &str)> = include_str!("message_codes.rs")
            .split("\npub const ")
            .filter_map(|item| {
                // A long constant breaks after `=`, so the value is the first
                // quoted text past the name.
                let (name, rest) = item.split_once(": &str =")?;
                // The chunk of `ERRORS` runs on into the tests; its name is no
                // identifier.
                let constant = name.chars().all(|c| c.is_ascii_uppercase() || c == '_');
                Some((name, rest.split('"').nth(1)?)).filter(|_| constant)
            })
            .collect();
        let listed: Vec<&str> = declared.iter().map(|(_, code)| *code).collect();
        let expected: Vec<&str> = ERRORS.iter().chain(VIEW_WORDED).copied().collect();
        assert_eq!(
            listed, expected,
            "every constant stands in its list, in order"
        );
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        let words: std::collections::HashSet<String> = files
            .iter()
            .filter(|file| !file.ends_with("message_codes.rs"))
            .flat_map(|file| {
                production_code(&std::fs::read_to_string(file).expect("source"))
                    .0
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect();
        let unused: Vec<&str> = declared
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| !words.contains(*name))
            .collect();
        assert!(unused.is_empty(), "codes nothing answers: {unused:?}");
    }

    #[test]
    fn every_error_code_is_worded_in_every_language() {
        for (lang, locale) in [
            (
                "ko",
                include_str!("../../../client/src/locales/ko/solution.json"),
            ),
            (
                "en",
                include_str!("../../../client/src/locales/en/solution.json"),
            ),
            (
                "zh",
                include_str!("../../../client/src/locales/zh/solution.json"),
            ),
        ] {
            let locale: serde_json::Value = serde_json::from_str(locale).expect("locale json");
            for code in ERRORS {
                let worded = code
                    .split('.')
                    .try_fold(&locale["server"], |node, part| node.get(part))
                    .and_then(serde_json::Value::as_str);
                assert!(worded.is_some(), "{lang}: server.{code}");
            }
        }
    }
}
