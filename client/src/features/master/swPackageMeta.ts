/**
 * Software constants and formatters shared by the software panels.
 *
 * Kept out of the component files for react-refresh/only-export-components.
 */
import type { components } from '../../api/generated';

/** Deployment target device type; the server OpenAPI enum `TargetDeviceType` is the source of truth. */
export type SwTargetDeviceType = components['schemas']['TargetDeviceType'];

// Exhaustive `Record`: when the server enum gains or renames a value, `gen:api` makes this fail to compile.
const ALL_TARGETS: Record<SwTargetDeviceType, true> = {
  server: true,
  robot_controller: true,
  charger_fw: true,
};
export const SW_TARGET_DEVICE_TYPES = Object.keys(ALL_TARGETS) as [
  SwTargetDeviceType,
  ...SwTargetDeviceType[],
];

/** OS of a release build; the server OpenAPI enum `ReleaseOs` is the source of truth. */
export type SwReleaseOs = components['schemas']['ReleaseOs'];

// Same exhaustiveness rule: a new server OS breaks compilation here.
const ALL_OS: Record<SwReleaseOs, true> = {
  linux: true,
  windows: true,
  macos: true,
};
export const SW_RELEASE_OS = Object.keys(ALL_OS) as [SwReleaseOs, ...SwReleaseOs[]];

/** Splits `os_list` (`"linux,windows"`) into an array; an empty string yields an empty array. */
export function parseOsList(osList: string): string[] {
  return osList ? osList.split(',') : [];
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

/**
 * Remote state of an installed instance, in the ledger's own vocabulary.
 *
 * `Unresponsive` separates "the process is running but does not answer `Alive`" (the agent checks
 * the OS process list) from `Unreachable` ("not running or cannot be reached"). Force stop opens
 * only on `Unresponsive`.
 */
export const SW_INSTANCE_STATES = [
  'Unknown',
  'Running',
  'Stopped',
  'Unresponsive',
  'Unreachable',
  'CrashLoop',
] as const;
export type SwInstanceState = (typeof SW_INSTANCE_STATES)[number];

export function asInstanceState(raw: string | null | undefined): SwInstanceState {
  return (SW_INSTANCE_STATES as readonly string[]).includes(raw ?? '')
    ? (raw as SwInstanceState)
    : 'Unknown';
}

/** Tone of a state, so the state reads by shape and color rather than by number. */
export const SW_STATE_COLOR: Record<SwInstanceState, 'success' | 'default' | 'error' | 'warning'> =
  {
    Running: 'success',
    Stopped: 'default',
    // Unresponsive is as severe as Unreachable, so both are red; the label tells them apart, and only Unresponsive allows force stop.
    Unresponsive: 'error',
    Unreachable: 'error',
    // It kept dying and the agent stopped restarting it: a person has to look.
    CrashLoop: 'error',
    Unknown: 'warning',
  };

/** What the host agent does when an install dies on its own; must match the server's options. */
export const SW_RESTART_POLICIES = ['off', 'on_failure', 'on_failure_rollback'] as const;
export type SwRestartPolicy = (typeof SW_RESTART_POLICIES)[number];

/**
 * What the host is, set once at approval. A different layer from the package's
 * `target_device_type` (deployment target label).
 */
export const SW_HOST_KINDS = ['Server', 'Robot', 'Equipment'] as const;
export type SwHostKind = (typeof SW_HOST_KINDS)[number];

/** Operations the screen can send; must match the server's `VERBS`. */
export const SW_CONTROL_VERBS = ['Start', 'Stop', 'Restart'] as const;
export type SwControlVerb = (typeof SW_CONTROL_VERBS)[number];

/** Whether each operation is open now. Closed buttons are disabled, never hidden. */
export interface SwOpsGate {
  observe: boolean;
  install: boolean;
  start: boolean;
  stop: boolean;
  update: boolean;
}

/**
 * State x operation table: which operations make sense in the current state.
 *
 * Closed buttons stay visible: if buttons shift around, the hand cannot find "stop".
 *
 * Force stop is not in this table. It opens on `Unresponsive` but is also closed by role
 * (`solution:forceStop`, Developer only) and by machine binding (hosts bound to a robot or
 * equipment need the fleet safety query first). Mixing those into one function would hide which
 * one closed it, so the instances panel resolves the three gates separately, each with its own
 * tooltip reason. Removal has no server contract, so there is no button for it.
 */
export function opsGate(state: SwInstanceState): SwOpsGate {
  switch (state) {
    case 'Running':
      // Do not start what is already running.
      return { observe: true, install: true, start: false, stop: true, update: true };
    case 'Stopped':
      return { observe: true, install: true, start: true, stop: false, update: true };
    case 'Unresponsive':
      // The process is alive but stuck; normal operations (start, stop, install) cannot reach it.
      // Force stop is the remedy and is gated outside this table. Only observe stays open.
      return { observe: true, install: false, start: false, stop: false, update: false };
    case 'CrashLoop':
      // Nothing runs, so there is nothing to stop. Start clears the loop and tries again; an
      // update can bring a version that does not die.
      return { observe: true, install: true, start: true, stop: false, update: true };
    case 'Unreachable':
      // Observe stays open: it is the only way a lost row comes back.
      return { observe: true, install: false, start: false, stop: false, update: false };
    default:
      // `Unknown` = nobody has observed it yet; observe is the first step and is highlighted.
      return { observe: true, install: true, start: true, stop: true, update: true };
  }
}

/** Why a button is closed; the tooltip looks up its text by this key. */
export function opsReason(state: SwInstanceState, op: keyof SwOpsGate): string {
  if (state === 'Unresponsive') return 'unresponsive';
  if (state === 'Unreachable') return 'unreachable';
  if (state === 'Running' && op === 'start') return 'alreadyRunning';
  if (state === 'Stopped' && op === 'stop') return 'alreadyStopped';
  if (state === 'CrashLoop' && op === 'stop') return 'crashLoopStopped';
  return 'unavailable';
}
