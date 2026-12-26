/** The scenario settings as typed: the share in percent, as a person says it. */
export interface JobSettingsDraft {
  cancelPercent: string;
  seed: string;
}

export interface JobSettings {
  /** Share of publications withdrawn on purpose, `0..=1`. */
  cancel_rate: number;
  seed: number;
}

/** `0.125` as `12.5`; rounded so a stored fraction does not show its binary tail. */
export function cancelPercent(rate: number): string {
  return String(Number((rate * 100).toFixed(4)));
}

export function settingsDraft(job: JobSettings): JobSettingsDraft {
  return { cancelPercent: cancelPercent(job.cancel_rate), seed: String(job.seed) };
}

/** Reads the two fields, `null` for one the server would refuse. */
export function readSettings(draft: JobSettingsDraft): { [K in keyof JobSettings]: JobSettings[K] | null } {
  const percentText = draft.cancelPercent.trim();
  const percent = Number(percentText);
  const seedText = draft.seed.trim();
  const seed = Number(seedText);
  return {
    cancel_rate: percentText !== '' && percent >= 0 && percent <= 100 ? Number((percent / 100).toFixed(6)) : null,
    // Past the safe range JSON would carry another number than the one typed.
    seed: seedText !== '' && Number.isSafeInteger(seed) && seed >= 0 ? seed : null,
  };
}
