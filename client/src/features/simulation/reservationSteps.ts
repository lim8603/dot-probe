/** What a dictated step does at its target; the contract's closed list, in the order a menu shows it. */
export const STEP_KINDS = ['move', 'pick', 'drop', 'work_instruction'] as const;
export type StepKind = (typeof STEP_KINDS)[number];

/** One step of a reservation's dictated sequence while it is edited. See ADR-037. */
export interface ReservationStep {
  /** Tells rows apart while they are moved; not saved. */
  key: string;
  kind: StepKind;
  /** Route node, zone or equipment id. */
  target: string;
  /** The stored step whole, so a field this screen does not know survives the save. */
  raw: Record<string, unknown>;
}

/**
 * Reads the stored steps, typed `unknown` by the contract. Entries that are no step are dropped:
 * the server lets none in.
 */
export function stepsOf(stored: unknown): ReservationStep[] {
  if (!Array.isArray(stored)) return [];
  return stored.flatMap((entry: unknown, i) => {
    if (typeof entry !== 'object' || entry === null) return [];
    const raw = entry as Record<string, unknown>;
    const kind = STEP_KINDS.find((k) => k === raw.kind);
    if (!kind || typeof raw.target !== 'string') return [];
    return [{ key: `stored-${i}`, kind, target: raw.target, raw }];
  });
}

/** The steps as the save body holds them. */
export function stepsBody(steps: readonly ReservationStep[]): Record<string, unknown>[] {
  return steps.map(({ raw, kind, target }) => ({ ...raw, kind, target: target.trim() }));
}

/** Steps to start dictating from: what the fleet would plan by itself for the two ends. */
export function plainHaul(origin: string, destination: string): ReservationStep[] {
  return [
    { key: 'haul-pick', kind: 'pick', target: origin.trim(), raw: {} },
    { key: 'haul-drop', kind: 'drop', target: destination.trim(), raw: {} },
  ];
}

/**
 * Whether the first pick or drop is a drop. Such an order must name the robot that carries the
 * payload, and the simulator names none, so the fleet refuses every order of the reservation.
 */
export function dropsBeforePicking(steps: readonly ReservationStep[]): boolean {
  return steps.find((s) => s.kind === 'pick' || s.kind === 'drop')?.kind === 'drop';
}
