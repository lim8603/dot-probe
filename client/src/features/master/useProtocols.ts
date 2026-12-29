/**
 * Shared protocol (direct communication profile) types, vocabularies and catalog hooks (see ADR-063).
 *
 * The catalog is the standard templates (system-provided) plus one organization's protocols.
 * Another organization's protocols do not exist for a solution (the server rejects them with 422),
 * so they are never offered.
 */
import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';

export type Protocol = components['schemas']['Protocol'];
export type ProtocolReference = components['schemas']['ProtocolReference'];
export type ProtocolBody = components['schemas']['ProtocolBody'];
export type ProtocolStage = components['schemas']['Stage'];
export type ProtocolBranch = components['schemas']['Branch'];
export type ProtocolSignal = components['schemas']['Signal'];

export const PROTOCOL_MEDIA = ['IR', 'RF', 'NONE'] as const;
/** A protocol's medium: the API types it as text, and the database holds only these. */
export type ProtocolMedium = (typeof PROTOCOL_MEDIA)[number];
export const SIGNAL_BEHAVIORS = ['LEVEL_HOLD', 'REQ', 'STATE_MIRROR', 'FAULT', 'DONT_CARE'] as const;
/** What a signal means to the executor apart from the stages, in the contract's order. See ADR-085. */
export const SIGNAL_ROLES = [
  'material',
  'pause',
  'error',
  'charging',
  'door_open',
  'door_closed',
] as const satisfies readonly components['schemas']['SignalRole'][];
/** What the robot does in a stage, in the order a run passes them. See ADR-085. */
export const STAGE_ACTIONS = [
  'dock',
  'transfer',
  'transfer_done',
  'charge_connect',
  'charge_disconnect',
  'undock',
  'pass',
] as const satisfies readonly components['schemas']['StageAction'][];

export const EMPTY_PROTOCOL_BODY: ProtocolBody = {
  signals: { robot_to_equipment: [], equipment_to_robot: [] },
  stages: [],
};

export type SignalDirection = keyof ProtocolBody['signals'];

/**
 * Applies `edit` to every list that names signals of `direction`: each stage's `output` (robot to
 * equipment) or `expect` and `expect_off` (equipment to robot), in the shared stages and in every
 * branch, plus each branch's `when`.
 *
 * Stages and branches reference signals by name, so a rename or removal has to reach all of them.
 * A list it misses keeps a name the map no longer has, and the server refuses the save (422).
 */
export function mapSignalNames(
  body: ProtocolBody,
  direction: SignalDirection,
  edit: (names: string[]) => string[],
): ProtocolBody {
  const equipment = direction === 'equipment_to_robot';
  const stage = (st: ProtocolStage): ProtocolStage =>
    equipment
      ? { ...st, expect: edit(st.expect), ...(st.expect_off ? { expect_off: edit(st.expect_off) } : {}) }
      : { ...st, output: edit(st.output) };
  return {
    ...body,
    stages: body.stages.map(stage),
    ...(body.branches
      ? {
          branches: body.branches.map((b) => ({
            ...b,
            when: equipment ? edit(b.when) : b.when,
            stages: b.stages.map(stage),
          })),
        }
      : {}),
  };
}

/**
 * Deep copy, so loading a template body into form state never touches the original.
 *
 * Copied whole rather than field by field: a save replaces the body, so a field left out here would
 * be erased by whoever opened the protocol to change something else, without a word on screen.
 */
export function cloneBody(body: ProtocolBody): ProtocolBody {
  return structuredClone(body);
}

/** The stages a panel edits: a branch's own, or the shared ones without `branch`. */
export function stagesOf(body: ProtocolBody, branch?: number): ProtocolStage[] {
  return branch === undefined ? body.stages : (body.branches?.[branch]?.stages ?? []);
}

/** `body` with those stages put in place of what {@link stagesOf} gives. */
export function withStages(body: ProtocolBody, stages: ProtocolStage[], branch?: number): ProtocolBody {
  if (branch === undefined) return { ...body, stages };
  return { ...body, branches: body.branches?.map((b, i) => (i === branch ? { ...b, stages } : b)) };
}

export const TAKEN_OVER = ['error', 'wait'] as const satisfies readonly components['schemas']['TakenOver'][];

/**
 * Whether a stage, shared or of a branch, moves a payload. Only such a protocol can have a transfer
 * finished from midway or followed by another with the robot still docked; the server refuses those
 * choices anywhere else. See ADR-085.
 */
export function movesPayload(body: ProtocolBody): boolean {
  const stages = [...body.stages, ...(body.branches ?? []).flatMap((b) => b.stages)];
  return stages.some((stage) => stage.action === 'transfer');
}

/**
 * Whether a robot can wait for a person who took it over during the transfer: there are signals to
 * hold and a stage that moves a payload. The server refuses the wait anywhere else. See ADR-085.
 */
export function canWaitForPerson(medium: string, body: ProtocolBody): boolean {
  return medium !== 'NONE' && movesPayload(body);
}

/** The body to save over `medium`: a choice goes where it cannot be, as its field is not shown there. */
export function bodyToSave(medium: string, body: ProtocolBody): ProtocolBody {
  const noWait = body.taken_over !== undefined && !canWaitForPerson(medium, body);
  const noTransfer = !movesPayload(body);
  const noMidway = body.finish_midway !== undefined && noTransfer;
  const noFollowOn = body.follow_on !== undefined && noTransfer;
  if (!noWait && !noMidway && !noFollowOn) return body;
  const saved = { ...body };
  if (noWait) delete saved.taken_over;
  if (noMidway) delete saved.finish_midway;
  if (noFollowOn) delete saved.follow_on;
  return saved;
}

/**
 * `body` with every stage and branch named by `label`: a standard template's English names become
 * the viewer's labels as the template seeds a protocol of their own, which then keeps them as its
 * own names (ADR-076).
 */
export function localStageNames(body: ProtocolBody, label: (name: string) => string): ProtocolBody {
  const named = <T extends { name: string }>(item: T): T => ({ ...item, name: label(item.name) });
  return {
    ...body,
    stages: body.stages.map(named),
    ...(body.branches ? { branches: body.branches.map((b) => ({ ...named(b), stages: b.stages.map(named) })) } : {}),
  };
}

/** The stage and branch names of `body` whose label differs, stored name → label: a clone's `stage_names`. */
export function stageLabels(body: ProtocolBody, label: (name: string) => string): Record<string, string> {
  const labels: Record<string, string> = {};
  const add = (name: string) => {
    const text = label(name);
    if (text !== name) labels[name] = text;
  };
  body.stages.forEach((stage) => add(stage.name));
  body.branches?.forEach((branch) => {
    add(branch.name);
    branch.stages.forEach((stage) => add(stage.name));
  });
  return labels;
}

export interface ProtocolCatalog {
  protocols: Protocol[];
  loading: boolean;
}

/** Every protocol matching `filters`; a catalog missing a row is a choice the user never sees. */
export function fetchProtocols(filters: Record<string, string>): Promise<Protocol[]> {
  return fetchAllPages<Protocol>('/protocols', { filters });
}

/**
 * Standard templates plus the protocols of `organizationId`. Without an organization, only the
 * templates, which is all a solution without an organization may reference.
 */
export function useProtocolCatalog(organizationId: string | null | undefined): ProtocolCatalog {
  const key = organizationId ?? '';
  const [state, setState] = useState<{ protocols: Protocol[]; loadedFor: string | null }>({
    protocols: [],
    loadedFor: null,
  });

  useEffect(() => {
    let cancelled = false;
    const requests = [fetchProtocols({ is_system: 'true' })];
    if (key) requests.push(fetchProtocols({ organization_id: key }));
    void Promise.all(requests)
      .then((pages) => {
        if (cancelled) return;
        const seen = new Set<string>();
        const merged = pages.flat().filter((p) => {
          if (seen.has(p.id)) return false;
          seen.add(p.id);
          return true;
        });
        setState({ protocols: merged, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState((prev) => ({ ...prev, loadedFor: key }));
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  return { protocols: state.protocols, loading: state.loadedFor !== key };
}

export interface ProtocolReferences {
  references: ProtocolReference[];
  loading: boolean;
  /** Why the last read failed; `references` is then empty without meaning there are none. */
  error: string | null;
}

/**
 * `GET /protocols/{id}/pins`: solutions referencing this protocol, live ones first. Source of the
 * detail card's referencing-solutions table and of the save note on how many solutions pin the
 * head version. Empty without `protocolId`.
 */
export function useProtocolReferences(protocolId: string | null | undefined): ProtocolReferences {
  const key = protocolId ?? '';
  const [state, setState] = useState<{
    references: ProtocolReference[];
    loadedFor: string | null;
    error: string | null;
  }>({ references: [], loadedFor: '', error: null });

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void apiClient
      .get<ProtocolReference[]>(`/protocols/${key}/pins`)
      .then((references) => {
        if (!cancelled) setState({ references, loadedFor: key, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) setState({ references: [], loadedFor: key, error: err instanceof Error ? err.message : String(err) });
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  // No key: empty list and no request. A new key hides the previous list.
  const current = key !== '' && state.loadedFor === key;
  return {
    references: current ? state.references : [],
    loading: key !== '' && !current,
    error: current ? state.error : null,
  };
}

/** What an equipment-to-robot signal must be in a stage: on (`expect`), off (`expect_off`) or either. */
export type EquipmentCell = 'on' | 'off' | 'any';

export function equipmentCellOf(stage: ProtocolStage, signal: string): EquipmentCell {
  if (stage.expect.includes(signal)) return 'on';
  return stage.expect_off?.includes(signal) ? 'off' : 'any';
}

/**
 * The stage after its equipment-to-robot cell for `signal` is pressed: either → on → off → either.
 *
 * Off is what matching would not look at otherwise, such as the equipment's payload sensor. A cell
 * holds one state, so a signal never sits in `expect` and `expect_off` at once (the server refuses
 * that), and an emptied off list is left out as the server leaves it. See ADR-085.
 */
export function cycleEquipmentCell(stage: ProtocolStage, signal: string): ProtocolStage {
  const expect = stage.expect.filter((s) => s !== signal);
  const off = (stage.expect_off ?? []).filter((s) => s !== signal);
  const now = equipmentCellOf(stage, signal);
  if (now === 'any') expect.push(signal);
  if (now === 'on') off.push(signal);
  const next: ProtocolStage = { ...stage, expect };
  delete next.expect_off;
  return off.length ? { ...next, expect_off: off } : next;
}

/** Whether a branch's first-stage cell is held on: a signal that picks the branch must be expected there. */
export function isBranchPick(index: number, signal: string, when: readonly string[]): boolean {
  return index === 0 && when.includes(signal);
}

/**
 * `cycleEquipmentCell` for a branch's own stages, leaving alone a cell that picks the branch: the
 * server refuses a branch whose first stage does not expect every `when` signal. See ADR-085.
 */
export function cycleBranchCell(stage: ProtocolStage, index: number, signal: string, when: readonly string[]): ProtocolStage {
  return isBranchPick(index, signal, when) ? stage : cycleEquipmentCell(stage, signal);
}
