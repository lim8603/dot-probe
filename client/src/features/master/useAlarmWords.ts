import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { AlarmChoice, AlarmEntry, AlarmGrade, AlarmSet } from './alarmSettings';

/** The closing brackets of a sentence that hold values, which an alarm not raised yet has none of. */
const VALUES_AT_END = /\s*[(（][^()（）]*\{\{.*$/;

/** The words of an alarm's settings, one set for the model card and the robot on the control view. */
export function useAlarmWords() {
  const { t } = useTranslation('solution');
  const { t: tFleet } = useTranslation('fleet');
  return useMemo(() => {
    // The keys are built from what the server sends, so they are outside the typed key set.
    const word = (key: string): string => (t as unknown as (key: string, o: object) => string)(key, { defaultValue: '' });
    const alarmWord = (key: string): string => (tFleet as unknown as (key: string, o: object) => string)(key, { defaultValue: '' });
    const percent = (permille: number) => String(permille / 10);
    return {
      /** What a person knows the alarm by: its own sentence, or the exchange whose steps are set as one. */
      name: ({ key }: Pick<AlarmEntry, 'key'>) =>
        word(`robotSettings.alarm.steps.${key}`) || alarmWord(`alarm.message.${key}`).replace(VALUES_AT_END, '') || key,
      grade: (grade: AlarmGrade) => alarmWord(`alarm.grade.${grade}`),
      category: (category: string) => alarmWord(`alarm.category.${category}`),
      stop: (stop: string) => word(`robotSettings.alarm.stop.${stop}`),
      /** Why the alarm is not free to set. */
      held: (held: string) => word(`robotSettings.alarm.held.${held}`),
      /** What is set beside the grade, in one line. */
      summary: (set: Omit<AlarmSet, 'code'>): string =>
        [
          set.stop && word(`robotSettings.alarm.stop.${set.stop}`),
          set.resume_hold_ms != null && t('robotSettings.alarm.said.resumeHold', { value: set.resume_hold_ms / 1000 }),
          set.slow_permille != null && t('robotSettings.alarm.said.slow', { value: percent(set.slow_permille) }),
          set.blocks_work != null && t(`robotSettings.alarm.blocks.${set.blocks_work ? 'yes' : 'no'}`),
          set.debounce_ms != null && t('robotSettings.alarm.said.debounce', { value: set.debounce_ms }),
        ]
          .filter(Boolean)
          .join(' · '),
      /** What a robot does at a grade, read from what the server says of it. */
      effect: (choice: AlarmChoice): string => {
        const does = choice.pauses
          ? t('robotSettings.alarm.effect.pauses')
          : choice.grade_slow_permille === 0
            ? t('robotSettings.alarm.effect.stops')
            : t('robotSettings.alarm.effect.slows', { value: percent(choice.grade_slow_permille) });
        return choice.grade_blocks_work ? `${does} · ${t('robotSettings.alarm.blocks.yes')}` : does;
      },
    };
  }, [t, tFleet]);
}
