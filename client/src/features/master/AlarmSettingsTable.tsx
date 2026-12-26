import { useMemo, useState } from 'react';
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { ArrowForward as BecomesIcon, DeleteOutline, Edit as EditIcon } from '../../components/icons';
import HintLabel from '../../components/master/HintLabel';
import PickField from '../../components/master/PickField';
import { COMBO_CHEVRON_LEFT_SX, RIGHT_INPUT } from '../../components/master/fieldStyles';
import { unitAdornment } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import { AlarmGradeChip } from '../fleet/AlarmQueueRow';
import {
  EMPTY_ALARM_DRAFT,
  alarmDraftOf,
  alarmRanges,
  alarmRows,
  alarmSetOf,
  choiceOf,
  fieldsAt,
  settable,
  withAlarm,
  type AlarmDraft,
  type AlarmEntry,
  type AlarmProblems,
  type AlarmRow,
  type AlarmSet,
} from './alarmSettings';
import type { NamedRefusal, RobotModelSettings } from './robotSettingsTypes';
import { useAlarmWords } from './useAlarmWords';
import { useSettingWords } from './useSettingWords';

/** The alarm being set: which, and what is typed. A `row` is one already set. */
interface Editing {
  key: string;
  row: AlarmRow | null;
  draft: AlarmDraft;
  problems: AlarmProblems;
}

const FIELD_GRID_SX = { display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: '16px' } as const;
const NO_ENTRIES: AlarmEntry[] = [];

/**
 * The alarms the model sets, as a table of those alone: of some hundred and seventy a site changes a
 * few, and the rest are as the robot has them. Adding one picks it by name; one nothing can be set of
 * stands in that list too, with why, so that nobody looks for it in vain.
 *
 * What may be set is read from the server's catalog, grade by grade, and never judged here: the same
 * rule refuses the save and the robot.
 */
export function AlarmSettingsTable({
  sets,
  entries,
  failed,
  limits,
  commonHold,
  refused,
  adding,
  onAddingChange,
  onChange,
}: {
  sets: readonly AlarmSet[];
  /** `null` until the catalog is read. */
  entries: AlarmEntry[] | null;
  failed: string | null;
  limits: RobotModelSettings['limits'];
  /** The hold every alarm without one of its own takes, in seconds; empty = not set. */
  commonHold: string;
  /** What the server refused of the last save, by alarm. */
  refused: readonly NamedRefusal[];
  adding: boolean;
  onAddingChange: (adding: boolean) => void;
  /** Given = editing. */
  onChange?: (sets: AlarmSet[]) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const words = useAlarmWords();
  const settingWords = useSettingWords();
  const [edited, setEdited] = useState<Editing | null>(null);
  const known = entries ?? NO_ENTRIES;
  const rows = useMemo(() => alarmRows(sets, known), [sets, known]);

  const editing: Editing | null = edited ?? (adding ? { key: '', row: null, draft: EMPTY_ALARM_DRAFT, problems: {} } : null);
  const close = () => {
    setEdited(null);
    onAddingChange(false);
  };
  const options = useMemo(() => {
    const taken = new Set(sets.map((set) => set.code));
    return known
      .filter((entry) => !entry.codes.some((code) => taken.has(code)))
      .map((entry) => {
        const free = settable(entry.alarm);
        const why = entry.alarm.held ? words.held(entry.alarm.held) : '';
        return {
          id: entry.key,
          label: words.name(entry),
          hint: [words.category(entry.alarm.category), words.grade(entry.alarm.grade), free ? '' : why].filter(Boolean).join(' · '),
          disabled: !free,
        };
      })
      .sort((a, b) => Number(a.disabled) - Number(b.disabled));
  }, [known, sets, words]);

  return (
    <>
      {failed !== null && (
        <Typography data-alarm-catalog-unread sx={{ fontSize: fs.body, color: 'probe.warningText', mt: 1.5 }}>
          {t('robotSettings.alarm.unread', { detail: failed })}
        </Typography>
      )}
      {rows.length === 0 ? (
        <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint', mt: 1.5 }}>{t('robotSettings.alarm.none')}</Typography>
      ) : (
        <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1, mt: 1.5 }} data-testid="alarm-settings">
          {rows.map((row, i) => {
            const grade = row.set.grade ?? row.alarm?.grade;
            const wrong = refused.filter((r) => r.code != null && row.codes.includes(r.code));
            return (
              <Stack
                key={row.key}
                data-alarm-setting={row.key}
                direction="row"
                alignItems="center"
                spacing={1.5}
                sx={{ px: 1.5, py: 0.75, minHeight: 44, borderTop: i === 0 ? 0 : 1, borderColor: 'divider' }}
              >
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Typography sx={{ fontSize: fs.body, fontWeight: 600, wordBreak: 'keep-all' }}>{words.name(row)}</Typography>
                  <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{words.summary(row.set)}</Typography>
                  {wrong.length > 0 && (
                    <Typography role="alert" sx={{ fontSize: fs.caption, color: 'error.main' }}>
                      {[...new Set(wrong.map((r) => `${settingWords.name(r.path)} — ${t(`robotSettings.reason.${r.reason}`)}`))].join(' · ')}
                    </Typography>
                  )}
                </Box>
                <Stack direction="row" alignItems="center" spacing={0.5} sx={{ flex: 'none' }}>
                  {row.set.grade && row.alarm && row.set.grade !== row.alarm.grade && (
                    <>
                      <AlarmGradeChip grade={row.alarm.grade} />
                      <BecomesIcon sx={{ fontSize: 14, color: 'text.secondary' }} />
                    </>
                  )}
                  {grade && <AlarmGradeChip grade={grade} />}
                </Stack>
                {onChange && (
                  <Stack direction="row" spacing={0.5} sx={{ flex: 'none' }}>
                    <RowIconButton
                      title={t('robotSettings.alarm.edit')}
                      disabled={!row.alarm}
                      onClick={() => setEdited({ key: row.key, row, draft: alarmDraftOf(row.set), problems: {} })}
                    >
                      <EditIcon />
                    </RowIconButton>
                    <RowIconButton
                      title={t('robotSettings.alarm.remove')}
                      color="error"
                      onClick={() => onChange(withAlarm(sets, row.codes, null))}
                    >
                      <DeleteOutline />
                    </RowIconButton>
                  </Stack>
                )}
              </Stack>
            );
          })}
        </Box>
      )}
      <Dialog open={editing !== null} onClose={close} maxWidth="sm" fullWidth>
        <DialogTitle>{t(editing?.row ? 'robotSettings.alarm.edit' : 'robotSettings.alarm.add')}</DialogTitle>
        {editing && (
          <AlarmForm
            editing={editing}
            options={editing.row ? [{ id: editing.key, label: words.name(editing.row) }] : options}
            entry={editing.row?.alarm ? { ...editing.row, alarm: editing.row.alarm } : (known.find((e) => e.key === editing.key) ?? null)}
            limits={limits}
            commonHold={commonHold}
            onEdit={setEdited}
          />
        )}
        <DialogActions>
          <Button variant="outlined" color="inherit" onClick={close}>
            {tc('action.cancel')}
          </Button>
          <AlarmFormSave
            editing={editing}
            entries={known}
            limits={limits}
            onProblems={(problems) => editing && setEdited({ ...editing, problems })}
            onSave={(codes, set) => {
              onChange?.(withAlarm(sets, codes, set));
              close();
            }}
          />
        </DialogActions>
      </Dialog>
    </>
  );
}

/** The alarm and its fields, those of the chosen grade alone. */
function AlarmForm({
  editing,
  options,
  entry,
  limits,
  commonHold,
  onEdit,
}: {
  editing: Editing;
  options: { id: string; label: string; hint?: string; disabled?: boolean }[];
  entry: AlarmEntry | null;
  limits: RobotModelSettings['limits'];
  commonHold: string;
  onEdit: (editing: Editing) => void;
}) {
  const { t } = useTranslation('solution');
  const words = useAlarmWords();
  const { draft, problems } = editing;
  const alarm = entry?.alarm ?? null;
  const choice = alarm && choiceOf(alarm, draft.grade);
  const fields = alarm ? fieldsAt(alarm, choice) : [];
  const ranges = choice && alarmRanges(choice, limits);
  const set = (over: Partial<AlarmDraft>) => onEdit({ ...editing, draft: { ...draft, ...over }, problems: {} });
  const byDefault = (value: string) => t('robotSettings.default', { value });

  const number = (field: 'debounce' | 'resumeHold' | 'slow', unit: string, placeholder: string) => {
    if (!fields.includes(field) || !ranges) return null;
    const wrong = problems[field];
    return (
      <TextField
        label={
          <HintLabel
            label={t(`robotSettings.alarm.field.${field}`)}
            hint={`${t(`robotSettings.alarm.hint.${field}`)} ${t('robotSettings.range', { ...ranges[field], unit })}`}
          />
        }
        value={draft[field]}
        onChange={(e) => set({ [field]: e.target.value })}
        error={wrong !== undefined}
        helperText={wrong && t('robotSettings.invalid.range', wrong)}
        placeholder={placeholder}
        slotProps={{
          inputLabel: { shrink: true },
          htmlInput: {
            ...RIGHT_INPUT.htmlInput,
            inputMode: 'decimal' as const,
            'aria-label': t(`robotSettings.alarm.field.${field}`),
            'data-alarm-field': field,
          },
          input: { endAdornment: unitAdornment(unit) },
        }}
      />
    );
  };
  const select = (field: 'grade' | 'stop' | 'blocksWork', empty: string, choices: { value: string; label: string; more?: string }[], help?: string) => {
    // Faint, as the placeholder of a number is: what holds while nothing is set.
    const unset = (
      <Box component="span" sx={{ color: 'probe.textFaint' }}>
        {empty}
      </Box>
    );
    return (
      <TextField
        select
        label={<HintLabel label={t(`robotSettings.alarm.field.${field}`)} hint={t(`robotSettings.alarm.hint.${field}`)} />}
        value={draft[field]}
        onChange={(e) => set({ [field]: e.target.value })}
        helperText={help}
        sx={COMBO_CHEVRON_LEFT_SX}
        slotProps={{
          inputLabel: { shrink: true },
          select: { displayEmpty: true, renderValue: (v) => choices.find((c) => c.value === v)?.label ?? unset },
          htmlInput: { 'aria-label': t(`robotSettings.alarm.field.${field}`), 'data-alarm-field': field },
        }}
      >
        <MenuItem value="">{unset}</MenuItem>
        {choices.map(({ value, label, more }) => (
          <MenuItem key={value} value={value} sx={{ gap: 1.5, justifyContent: 'space-between' }}>
            {label}
            {more && (
              <Box component="span" sx={{ fontSize: fs.caption, color: 'text.secondary' }}>
                {more}
              </Box>
            )}
          </MenuItem>
        ))}
      </TextField>
    );
  };

  return (
    <DialogContent>
      <Stack spacing={2} sx={{ pt: 1 }}>
        <PickField
          value={editing.key}
          onChange={(key) => onEdit({ key, row: null, draft: EMPTY_ALARM_DRAFT, problems: {} })}
          options={options}
          name={t('robotSettings.alarm.field.alarm')}
          label={t('robotSettings.alarm.field.alarm')}
          placeholder={t('robotSettings.alarm.search')}
          disabled={editing.row !== null}
          autoFocus={editing.row === null}
          testId="alarm-pick"
        />
        {alarm && choice && (
          <>
            {select(
              'grade',
              byDefault(words.grade(alarm.grade)),
              alarm.choices.map((c) => ({ value: c.grade, label: words.grade(c.grade), more: words.effect(c) })),
              [words.effect(choice), alarm.held && words.held(alarm.held)].filter(Boolean).join(' — '),
            )}
            <Box sx={FIELD_GRID_SX}>
              {fields.includes('stop') &&
                select(
                  'stop',
                  byDefault(words.stop(alarm.stop)),
                  choice.stops.map((stop) => ({ value: stop, label: words.stop(stop) })),
                )}
              {number(
                'resumeHold',
                t('robotSettings.unit.seconds'),
                commonHold.trim() !== ''
                  ? t('robotSettings.alarm.common', { value: commonHold.trim() })
                  : byDefault(String(alarm.resume_hold_ms / 1000)),
              )}
              {number('slow', '%', byDefault(String(choice.grade_slow_permille / 10)))}
              {fields.includes('blocksWork') &&
                select(
                  'blocksWork',
                  byDefault(t(`robotSettings.alarm.blocks.${choice.grade_blocks_work ? 'yes' : 'no'}`)),
                  choice.blocks_work.map((blocks) => {
                    const value = blocks ? 'yes' : 'no';
                    return { value, label: t(`robotSettings.alarm.blocks.${value}`) };
                  }),
                )}
              {number('debounce', 'ms', byDefault(String(alarm.debounce_ms)))}
            </Box>
          </>
        )}
      </Stack>
    </DialogContent>
  );
}

/** An alarm nothing is set of is no setting, so the button waits for a value. */
function AlarmFormSave({
  editing,
  entries,
  limits,
  onProblems,
  onSave,
}: {
  editing: Editing | null;
  entries: readonly AlarmEntry[];
  limits: RobotModelSettings['limits'];
  onProblems: (problems: AlarmProblems) => void;
  onSave: (codes: string[], set: Omit<AlarmSet, 'code'>) => void;
}) {
  const { t: tc } = useTranslation('common');
  const entry = editing && (editing.row ?? entries.find((e) => e.key === editing.key) ?? null);
  const result = editing && entry?.alarm ? alarmSetOf(entry.alarm, editing.draft, limits) : null;
  const wrong = result !== null && Object.keys(result.problems).length > 0;
  return (
    <Button
      variant="contained"
      disabled={!result || (!result.set && !wrong)}
      data-testid="alarm-setting-ok"
      onClick={() => {
        if (!result || !entry) return;
        if (wrong) onProblems(result.problems);
        else if (result.set) onSave(entry.codes, result.set);
      }}
    >
      {tc(editing?.row ? 'action.save' : 'action.add')}
    </Button>
  );
}
