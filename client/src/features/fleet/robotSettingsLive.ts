import { SETTING_FIELDS, type RobotSettingField } from '../master/robotSettingsForm';
import { alarmsSet, type AlarmSet } from '../master/alarmSettings';
import type {
  ModelSettings,
  NamedWait,
  RobotSettingsLive,
  SettingPath,
  SettingRefusalReason,
} from '../master/robotSettingsTypes';
import { fleetRequest } from './fleetRest';

/**
 * `GET /robots/{id}/settings`: what the fleet hands the robot of its model's settings, and what the
 * robot makes of them.
 *
 * @throws `FleetRequestError` with the server's reason.
 */
export async function fetchRobotSettings(robotId: string, token: string, signal?: AbortSignal): Promise<RobotSettingsLive> {
  const response = await fleetRequest(`/robots/${encodeURIComponent(robotId)}/settings`, token, { signal });
  return (await response.json()) as RobotSettingsLive;
}

/** One setting of a robot as the dialog lists it. */
export interface SettingRow {
  key: string;
  path: SettingPath;
  /** The alarm code, for a value of one code's. */
  code: string | null;
  /** The setting as whoever named it wrote it. */
  written: string;
  /** The value the model sets, in words; `null` = it does not, or this console does not show its value. */
  sent: string | null;
  /** The value the robot runs by, likewise; `null` = it has not said. */
  inForce: string | null;
  refused: SettingRefusalReason | null;
  waits: NamedWait['until'] | null;
}

/**
 * What the robot waits for, in the words' key. How it works at a dock changes only with nothing
 * aboard: a payload taken in one way may not be set down the other.
 */
export function waitsUntil(row: Pick<SettingRow, 'path'>, until: NamedWait['until']) {
  const atDock = /^(faces|fork|precise_drive)(\.|$)/.test(row.path);
  return until === 'standing' && atDock ? 'standing_unloaded' : until;
}

/** Whether a refusal or a wait named `named` is about `path`: itself, a group it is in, or all of them. */
const covers = (named: SettingPath, path: SettingPath) =>
  named === 'settings' || named === path || path.startsWith(`${named}.`) || named.startsWith(`${path}.`);

/**
 * The rows, what waits on a person first: refused, then waiting, then the values the model sets, then
 * those the robot's file does. A refusal or a wait about a value this console has no field for gets a
 * row of its own, so none goes unsaid.
 *
 * `alarmText` words what is set of one alarm; `null` = as the robot's catalog has it, since a robot
 * says only the alarms it runs by otherwise.
 */
export function settingRows(
  live: RobotSettingsLive,
  valueOf: (field: RobotSettingField, settings: ModelSettings | null | undefined) => string,
  alarmText: (set: AlarmSet | null) => string,
): SettingRow[] {
  const fields = SETTING_FIELDS.filter((f) => f.path !== 'fork.leave.within_mm');
  const rows: SettingRow[] = fields.map((field) => ({
    key: field.path,
    path: field.path,
    code: null,
    written: field.path,
    sent: valueOf(field, live.sent) || null,
    inForce: valueOf(field, live.in_force) || null,
    // A whole group may be refused where the model sets one value of it; the others are the file's anyway.
    refused: null,
    waits: null,
  }));
  const runs = new Map(alarmsSet(live.in_force).map((set) => [set.code, set]));
  for (const set of alarmsSet(live.sent)) {
    rows.push({
      key: `alarms.${set.code}`,
      path: 'alarms.codes',
      code: set.code,
      written: set.code,
      sent: alarmText(set),
      inForce: live.in_force ? alarmText(runs.get(set.code) ?? null) : null,
      refused: null,
      waits: null,
    });
  }
  const place = (named: { path: SettingPath; code?: string | null; name: string }, mark: Partial<SettingRow>) => {
    const hit = rows.filter(
      (row) => row.sent !== null && covers(named.path, row.path) && (named.code == null || row.code === named.code),
    );
    if (hit.length > 0) {
      for (const row of hit) Object.assign(row, mark);
      return;
    }
    const key = `${named.path}:${named.name}`;
    const own = rows.find((row) => row.key === key);
    if (own) Object.assign(own, mark);
    else {
      rows.push({
        key,
        path: named.path,
        code: named.code ?? null,
        written: named.name,
        sent: null,
        inForce: null,
        refused: null,
        waits: null,
        ...mark,
      });
    }
  };
  for (const refusal of live.refused) place(refusal, { refused: refusal.reason });
  for (const wait of live.waiting) place(wait, { waits: wait.until });
  // What the robot neither runs by nor is set has nothing to say, as a fork's values on a robot without one.
  const said = rows.filter((row) => row.sent !== null || row.inForce !== null || row.refused || row.waits);
  const rank = (row: SettingRow) => (row.refused ? 0 : row.waits ? 1 : row.sent !== null ? 2 : 3);
  return said.map((row, i) => ({ row, i })).sort((a, b) => rank(a.row) - rank(b.row) || a.i - b.i).map(({ row }) => row);
}
