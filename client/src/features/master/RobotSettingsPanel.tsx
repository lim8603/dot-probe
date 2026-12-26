import { useState } from 'react';
import { Box, Button, MenuItem, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Add as AddIcon } from '../../components/icons';
import HintLabel from '../../components/master/HintLabel';
import { COMBO_CHEVRON_LEFT_SX, RIGHT_INPUT } from '../../components/master/fieldStyles';
import { unitAdornment } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import { AlarmSettingsTable } from './AlarmSettingsTable';
import { alarmsSet, type AlarmSet } from './alarmSettings';
import { DriveCell, DriveSection } from './DriveLimitsParts';
import {
  CHECK_CHOICES,
  LEAVE_CHOICES,
  SETTING_GROUPS,
  fieldShown,
  nameKey,
  shownRange,
  textAt,
  type RobotSettingField,
  type RobotSettingsDraft,
  type SettingProblem,
  type SettingProblems,
} from './robotSettingsForm';
import type { ModelSettings, NamedRefusal, RobotModelSettings } from './robotSettingsTypes';
import type { RobotAlarmCatalogRead } from './useRobotAlarmCatalog';
import { choiceKey, useSettingWords } from './useSettingWords';

const GRID_SX = { display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))', gap: '12px 16px' } as const;

/**
 * A driving robot model's settings tab: what the site sets on every robot of the model instead of in
 * each robot's own file. Read with `draft` absent; with it, every field edits.
 *
 * A field left empty is the robot file's to say, which is not the same as its default: the default is
 * what a robot runs by where its file is silent too, so the two are said apart. What a robot runs by
 * now is not here but on the control view, where the robot is.
 */
export default function RobotSettingsPanel({
  read,
  draft,
  problems = {},
  onDraftChange,
  catalog,
  alarms,
  refusedAlarms = [],
  onAlarmsChange,
}: {
  read: RobotModelSettings;
  draft?: RobotSettingsDraft;
  problems?: SettingProblems;
  onDraftChange?: (draft: RobotSettingsDraft) => void;
  catalog: RobotAlarmCatalogRead;
  /** The alarms set in the draft. */
  alarms?: readonly AlarmSet[];
  refusedAlarms?: readonly NamedRefusal[];
  onAlarmsChange?: (alarms: AlarmSet[]) => void;
}) {
  const [adding, setAdding] = useState(false);
  const { t } = useTranslation('solution');
  const { name, valueOf } = useSettingWords();
  const tKey = t as unknown as (key: string) => string;

  const byDefault = (field: RobotSettingField): string | null => {
    if (field.uncheckedWithout) return t('robotSettings.default', { value: t('robotSettings.unchecked') });
    const value = textAt(read.defaults, field);
    return value === '' ? null : t('robotSettings.default', { value: valueOf(field, read.defaults) });
  };
  const hint = (field: RobotSettingField) => {
    const range = shownRange(field, read.limits);
    const lines = [
      tKey(`robotSettings.hint.${nameKey(field.path)}`),
      byDefault(field),
      range && field.unit ? t('robotSettings.range', { ...range, unit: t(`robotSettings.unit.${field.unit}`) }) : null,
    ].filter(Boolean);
    return lines.map((line, i) => (
      <Box key={line} component="span" sx={{ display: 'block', mt: i === 0 ? 0 : 0.5 }}>
        {line}
      </Box>
    ));
  };
  const wrong = (problem: SettingProblem): string => {
    switch (problem.kind) {
      case 'range':
        return t('robotSettings.invalid.range', { min: problem.min, max: problem.max });
      case 'whole':
        return t('robotSettings.invalid.whole', { min: problem.min, max: problem.max });
      case 'pair':
      case 'four':
        return t(`robotSettings.invalid.${problem.kind}`);
      case 'refused':
        return t(`robotSettings.reason.${problem.reason}`);
    }
  };

  const editor = (field: RobotSettingField, edited: RobotSettingsDraft) => {
    const problem = problems[field.path];
    const choices = field.kind === 'check' ? CHECK_CHOICES : field.kind === 'leave' ? LEAVE_CHOICES : null;
    return (
      <TextField
        key={field.path}
        select={choices !== null}
        label={<HintLabel label={name(field.path)} hint={hint(field)} />}
        value={edited[field.path] ?? ''}
        onChange={(e) => onDraftChange?.({ ...edited, [field.path]: e.target.value })}
        error={problem !== undefined}
        helperText={problem && wrong(problem)}
        placeholder={t('robotSettings.byFile')}
        sx={choices ? COMBO_CHEVRON_LEFT_SX : undefined}
        slotProps={{
          inputLabel: { shrink: true },
          select: { displayEmpty: true },
          htmlInput: {
            ...(choices ? {} : { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal' as const }),
            'aria-label': name(field.path),
            'data-robot-setting-field': field.path,
          },
          input: field.unit ? { endAdornment: unitAdornment(t(`robotSettings.unit.${field.unit}`)) } : undefined,
        }}
      >
        {choices && [
          <MenuItem key="" value="">
            <Box component="span" sx={{ color: 'text.secondary' }}>
              {t('robotSettings.byFile')}
            </Box>
          </MenuItem>,
          ...choices.map((choice) => (
            <MenuItem key={choice} value={choice}>
              {t(choiceKey(field, choice))}
            </MenuItem>
          )),
        ]}
      </TextField>
    );
  };

  const cell = (field: RobotSettingField, settings: ModelSettings) => {
    const set = textAt(settings, field) !== '';
    return (
      <Box key={field.path} data-robot-setting={field.path}>
        <DriveCell label={<HintLabel label={name(field.path)} hint={hint(field)} />}>
          {set ? (
            <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 600, fontVariantNumeric: 'tabular-nums' }}>
              {valueOf(field, settings)}
            </Typography>
          ) : (
            <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>
              {[t('robotSettings.byFile'), byDefault(field)].filter(Boolean).join(' · ')}
            </Typography>
          )}
        </DriveCell>
      </Box>
    );
  };

  return (
    <Box data-testid="robot-settings-tab">
      {SETTING_GROUPS.map(({ group, fields }) => (
        <DriveSection
          key={group}
          title={t(`robotSettings.group.${group}`)}
          action={
            group === 'alarms' && draft ? (
              <Button
                size="small"
                variant="outlined"
                color="inherit"
                startIcon={<AddIcon />}
                disabled={!catalog.entries}
                onClick={() => setAdding(true)}
                data-testid="alarm-setting-add"
              >
                {t('robotSettings.alarm.add')}
              </Button>
            ) : undefined
          }
        >
          <Box sx={GRID_SX}>
            {draft
              ? fields.filter((f) => fieldShown(f, draft['fork.leave'])).map((f) => editor(f, draft))
              : // The height left is said with the choice it belongs to.
                fields.filter((f) => f.path !== 'fork.leave.within_mm').map((f) => cell(f, read.settings))}
          </Box>
          {group === 'alarms' && (
            <AlarmSettingsTable
              sets={alarms ?? alarmsSet(read.settings)}
              entries={catalog.entries}
              failed={catalog.failed}
              limits={read.limits}
              commonHold={draft?.['alarms.resume_hold_ms'] ?? ''}
              refused={refusedAlarms}
              adding={adding}
              onAddingChange={setAdding}
              onChange={draft ? onAlarmsChange : undefined}
            />
          )}
        </DriveSection>
      ))}
    </Box>
  );
}
