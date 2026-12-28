import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { SETTING_FIELDS, nameKey, textAt, type RobotSettingField } from './robotSettingsForm';
import { facesTyped, sideAt } from './robotFaces';
import type { ModelSettings, SettingPath } from './robotSettingsTypes';

/** Key of a choice's words, which differ by what is chosen. */
export function choiceKey(field: Pick<RobotSettingField, 'words'>, choice: 'yes' | 'no' | 'at_once' | 'within') {
  if (choice === 'at_once' || choice === 'within' || !field.words) return `robotSettings.choice.${choice}` as const;
  return `robotSettings.choice.${field.words}.${choice}` as const;
}

const WITHIN = SETTING_FIELDS.find((f) => f.path === 'fork.leave.within_mm')!;

/** The words of a robot model's settings, one set for the model card and the robot on the control view. */
export function useSettingWords() {
  const { t } = useTranslation('solution');
  const name = useCallback(
    (path: SettingPath) => (t as unknown as (key: string) => string)(`robotSettings.name.${nameKey(path)}`),
    [t],
  );
  /** A field's value in words with its unit; empty where `settings` do not say it. */
  const valueOf = useCallback(
    (field: RobotSettingField, settings: ModelSettings | null | undefined): string => {
      const text = textAt(settings, field);
      if (text === '') return '';
      if (field.path === 'fork.leave' && text === 'within') {
        return t('robotSettings.leaveWithin', { mm: textAt(settings, WITHIN) });
      }
      if (field.kind === 'faces') {
        const word = (deg: number) => {
          const side = sideAt(deg);
          if (side) return t(`robotSettings.face.${side}`);
          return t(deg > 0 ? 'robotSettings.face.leftBy' : 'robotSettings.face.rightBy', { deg: Math.abs(deg) });
        };
        return facesTyped(text).map(word).join(' · ');
      }
      return field.unit
        ? t(`robotSettings.value.${field.unit}`, { value: text })
        : t(choiceKey(field, text as 'yes'));
    },
    [t],
  );
  return { name, valueOf };
}
