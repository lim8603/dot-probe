import type { FirstFiring } from './orderSimTypes';

/** The scenario settings as typed: the share in percent, as a person says it. */
export interface JobSettingsDraft {
  cancelPercent: string;
  seed: string;
  /** Empty = each order's own origin. */
  cancelDestination: string;
  /** Empty = the simulator's own setting. */
  firstFiring: FirstFiring | '';
}

export interface JobSettings {
  /** Share of publications withdrawn on purpose, `0..=1`. */
  cancel_rate: number;
  seed: number;
  /** Where a payload goes once the fleet refuses to withdraw its order; `null` = back to the order's origin. */
  cancel_destination?: string | null;
  /** When each reservation publishes first; `null` = as the simulator is set. */
  first_firing?: FirstFiring | null;
}

/** `0.125` as `12.5`; rounded so a stored fraction does not show its binary tail. */
export function cancelPercent(rate: number): string {
  return String(Number((rate * 100).toFixed(4)));
}

export function settingsDraft(job: JobSettings): JobSettingsDraft {
  return {
    cancelPercent: cancelPercent(job.cancel_rate),
    seed: String(job.seed),
    cancelDestination: job.cancel_destination ?? '',
    firstFiring: job.first_firing ?? '',
  };
}

/**
 * Reads the draft. The two numbers are `null` where the server would refuse them; the other two are
 * `null` where they are left to the order and to the simulator.
 */
export function readSettings(draft: JobSettingsDraft): {
  cancel_rate: number | null;
  seed: number | null;
  cancel_destination: string | null;
  first_firing: FirstFiring | null;
} {
  const percentText = draft.cancelPercent.trim();
  const percent = Number(percentText);
  const seedText = draft.seed.trim();
  const seed = Number(seedText);
  return {
    cancel_rate: percentText !== '' && percent >= 0 && percent <= 100 ? Number((percent / 100).toFixed(6)) : null,
    // Past the safe range JSON would carry another number than the one typed.
    seed: seedText !== '' && Number.isSafeInteger(seed) && seed >= 0 ? seed : null,
    cancel_destination: draft.cancelDestination.trim() || null,
    first_firing: draft.firstFiring || null,
  };
}
