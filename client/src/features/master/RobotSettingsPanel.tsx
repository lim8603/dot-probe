import { useEffect, useRef, useState } from 'react';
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
import RobotFaceDial from '../../components/master/RobotFaceDial';
import {
  CHECK_CHOICES,
  LEAVE_CHOICES,
  SETTING_FIELDS,
  SETTING_GROUPS,
  fieldShown,
  nameKey,
  shownRange,
  textAt,
  type RobotSettingField,
  type RobotSettingGroup,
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
  problems,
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
  const [opened, setOpened] = useState<ReadonlySet<RobotSettingGroup>>(new Set());
  // What holds a save is never left folded away.
  const hiding = SETTING_GROUPS.filter((g) => g.folds && !opened.has(g.group) && g.fields.some((f) => problems?.[f.path]));
  if (hiding.length > 0) setOpened(new Set([...opened, ...hiding.map((g) => g.group)]));
  // The card is longer than the screen: the first field that holds the save is brought into view.
  const tab = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const first = SETTING_FIELDS.find((f) => problems?.[f.path]);
    const input = first && tab.current?.querySelector<HTMLElement>(`[data-robot-setting-field="${first.path}"]`);
    if (!input) return;
    input.focus({ preventScroll: true });
    (input.closest('.MuiFormControl-root') ?? input).scrollIntoView({ block: 'center' });
  }, [problems]);
  const toggle = (group: RobotSettingGroup) => {
    const next = new Set(opened);
    if (!next.delete(group)) next.add(group);
    setOpened(next);
  };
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
      case 'faces':
        return t(`robotSettings.invalid.${problem.kind}`, { min: problem.min, max: problem.max });
      case 'pair':
      case 'four':
        return t(`robotSettings.invalid.${problem.kind}`);
      case 'refused':
        return t(`robotSettings.reason.${problem.reason}`);
    }
  };

  const editor = (field: RobotSettingField, edited: RobotSettingsDraft) => {
    const problem = problems?.[field.path];
    const choices = field.kind === 'check' ? CHECK_CHOICES : field.kind === 'leave' ? LEAVE_CHOICES : null;
    const type = (value: string) => onDraftChange?.({ ...edited, [field.path]: value });
    const input = (
      <TextField
        key={field.path}
        select={choices !== null}
        label={<HintLabel label={name(field.path)} hint={hint(field)} />}
        value={edited[field.path] ?? ''}
        onChange={(e) => type(e.target.value)}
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
    if (field.kind !== 'faces') return input;
    return (
      <Box key={field.path} data-robot-faces={field.path}>
        {input}
        <RobotFaceDial label={name(field.path)} value={edited[field.path] ?? ''} onChange={type} />
      </Box>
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

  const summary = (fields: readonly RobotSettingField[]) => {
    const n = fields.filter((f) => (draft ? (draft[f.path] ?? '') : textAt(read.settings, f)).trim() !== '').length;
    return n > 0 ? t('robotSettings.folded.set', { n }) : t('robotSettings.folded.none');
  };

  return (
    <Box ref={tab} data-testid="robot-settings-tab">
      {SETTING_GROUPS.map(({ group, folds, fields }) => (
        <DriveSection
          key={group}
          title={t(`robotSettings.group.${group}`)}
          fold={folds ? { open: opened.has(group), summary: summary(fields), onToggle: () => toggle(group) } : undefined}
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
