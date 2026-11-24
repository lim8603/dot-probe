import { useState, type ReactNode } from 'react';
import {
  Box,
  Button,
  type SxProps,
  type Theme,
  IconButton,
  MenuItem,
  Stack,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { systemStageName } from '../../lib/systemNames';
import { Close as CloseIcon } from '../../components/icons';
import {
  SIGNAL_BEHAVIORS,
  SIGNAL_ROLES,
  STAGE_ACTIONS,
  mapSignalNames,
  type ProtocolBody,
  type ProtocolSignal,
  type ProtocolStage,
  type SignalDirection as Direction,
} from './useProtocols';
import { MONO_FONT } from '../../theme/theme';
import { unitAdornment } from '../../components/master/withUnit';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';

/** Where a direction's signals live inside a stage: robot-to-equipment is `output`, equipment-to-robot is `expect`. */
const STAGE_KEY: Record<Direction, 'output' | 'expect'> = {
  robot_to_equipment: 'output',
  equipment_to_robot: 'expect',
};

const CELL = 34;
const LABEL_WIDTH = 88;
/** Width of the stage action column, which fits its longest word ("charge disconnect"). */
const ACTION_WIDTH = 132;
/** Width that fits the sequence panel header (title, stage count, direction toggle) on one line. */
const SEQUENCE_HEAD_WIDTH = 360;

export interface ProtocolBodyEditorProps {
  body: ProtocolBody;
  /** Omit for read-only (detail card). */
  onChange?: (next: ProtocolBody) => void;
  /** A standard template's body, whose stage names show in the viewer's language. */
  system?: boolean;
}

/**
 * Protocol body panels: the stage sequence is a timing chart for one direction at a time (rows =
 * signals, columns = stages 0..n, a cell = whether the signal is on in that stage), the bit panel
 * beside it lists the same direction's signals and bit positions, and the stage table below gives
 * each stage's name, signal combination (robot / equipment) and timeout on one row. Authoring
 * happens in the same panels.
 *
 * The server (422) owns rule validation (unique bits, unique names, no dangling signal
 * references); the editor only makes impossible states unrepresentable, such as toggling the same
 * name twice.
 */
export default function ProtocolBodyEditor({ body, onChange, system }: ProtocolBodyEditorProps) {
  const { t } = useTranslation('solution');
  const stageName = (name: string) => systemStageName(t, name, system);
  const readOnly = !onChange;
  // One direction at a time; the grid and the bit table show the same direction.
  const [direction, setDirection] = useState<Direction>('robot_to_equipment');
  const stages = body.stages;

  const emit = (next: ProtocolBody) => onChange?.(next);

  const setStage = (index: number, patch: Partial<ProtocolStage>) =>
    emit({
      ...body,
      stages: stages.map((st, i) => (i === index ? { ...st, ...patch } : st)),
    });

  const toggle = (direction: Direction, signal: string, index: number) => {
    if (readOnly) return;
    const key = STAGE_KEY[direction];
    const current = stages[index][key];
    const next = current.includes(signal)
      ? current.filter((s) => s !== signal)
      : [...current, signal];
    setStage(index, { [key]: next });
  };

  const setSignal = (direction: Direction, index: number, patch: Partial<ProtocolSignal>) => {
    const list = body.signals[direction];
    const before = list[index];
    const after = { ...before, ...patch };
    const next = { ...body, signals: { ...body.signals, [direction]: list.map((s, i) => (i === index ? after : s)) } };
    const renamed = patch.name !== undefined && patch.name !== before.name;
    emit(
      renamed
        ? mapSignalNames(next, direction, (names) => names.map((n) => (n === before.name ? after.name : n)))
        : next,
    );
  };

  const addSignal = (direction: Direction) => {
    const list = body.signals[direction];
    const used = new Set(list.map((s) => s.bit));
    let bit = 0;
    while (used.has(bit) && bit < 8) bit += 1;
    emit({
      ...body,
      signals: {
        ...body.signals,
        [direction]: [...list, { bit, name: `SIG${list.length + 1}`, behavior: 'LEVEL_HOLD' }],
      },
    });
  };

  const removeSignal = (direction: Direction, index: number) => {
    const list = body.signals[direction];
    const name = list[index].name;
    const next = { ...body, signals: { ...body.signals, [direction]: list.filter((_, i) => i !== index) } };
    emit(mapSignalNames(next, direction, (names) => names.filter((n) => n !== name)));
  };

  const addStage = () =>
    emit({
      ...body,
      stages: [...stages, { name: `${t('protocols.editor.stage')} ${stages.length}`, expect: [], output: [], timeout_s: 30 }],
    });

  const removeLastStage = () => emit({ ...body, stages: stages.slice(0, -1) });

  const signals = body.signals[direction];
  // Signal behaviors, roles and stage actions show as localized words, not the stored code.
  const behaviorLabel = (behavior: string) => t(`protocols.behavior.${behavior}`, { defaultValue: behavior });
  const roleLabel = (role: (typeof SIGNAL_ROLES)[number]) => t(`protocols.editor.roles.${role}`);
  const actionLabel = (action: (typeof STAGE_ACTIONS)[number]) => t(`protocols.editor.actions.${action}`);
  // Width that shows every stage; when the card is narrower, the bit panel wraps below.
  const sequenceWidth = Math.max(SEQUENCE_HEAD_WIDTH, LABEL_WIDTH + stages.length * CELL + 24);
  const directionLabel =
    direction === 'robot_to_equipment'
      ? t('protocols.direction.robot_to_equipment')
      : t('protocols.direction.equipment_to_robot');

  return (
    <Stack spacing={3} data-protocol-editor={readOnly ? 'readonly' : 'editable'}>
      {/* The two panels sit side by side by card width, not viewport; when narrow the bit panel wraps below. */}
      <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 3, alignItems: 'flex-start' }}>
        <Panel
          title={t('protocols.editor.sequence')}
          meta={t('protocols.editor.stageCount', { count: stages.length })}
          sx={{ flex: `1 1 ${sequenceWidth}px` }}
          actions={
            <ToggleButtonGroup
              exclusive
              value={direction}
              onChange={(_, next: Direction | null) => next && setDirection(next)}
              data-protocol-direction-toggle
              sx={{ flex: 'none', whiteSpace: 'nowrap' }}
            >
              <ToggleButton value="robot_to_equipment">{t('protocols.direction.robot_to_equipment')}</ToggleButton>
              <ToggleButton value="equipment_to_robot">{t('protocols.direction.equipment_to_robot')}</ToggleButton>
            </ToggleButtonGroup>
          }
        >
          {stages.length === 0 ? (
            <Typography variant="caption" color="probe.textFaint" sx={{ display: 'block', py: 1.5 }}>
              {t('protocols.editor.empty')}
            </Typography>
          ) : (
            <Box sx={{ overflowX: 'auto', py: 1.5 }}>
              <Box component="table" sx={{ borderCollapse: 'collapse', minWidth: LABEL_WIDTH + stages.length * CELL }}>
                <Box component="thead">
                  <Box component="tr">
                    <Box component="td" sx={{ width: LABEL_WIDTH }}>
                      <Typography variant="caption" color="text.secondary">
                        {t('protocols.editor.signal')}
                      </Typography>
                    </Box>
                    {stages.map((stage, index) => (
                      <Box component="th" key={index} sx={{ width: CELL, p: 0.25, verticalAlign: 'bottom', fontWeight: 400 }}>
                        <Tooltip title={`${index} · ${stageName(stage.name)} · ${stage.timeout_s} s`}>
                          <Typography variant="caption" display="block" textAlign="center" color="text.secondary">
                            {index}
                          </Typography>
                        </Tooltip>
                      </Box>
                    ))}
                  </Box>
                </Box>
                <Box component="tbody" data-protocol-direction={direction}>
                  {signals.map((signal) => (
                    <Box component="tr" key={`${direction}-${signal.name}-${signal.bit}`} data-protocol-signal={signal.name}>
                      <Box component="td" sx={{ pr: 1, py: 0.25, width: LABEL_WIDTH }}>
                        <Typography variant="caption" fontWeight={700} fontFamily={MONO_FONT} noWrap>
                          {signal.name}
                        </Typography>
                      </Box>
                      {stages.map((stage, index) => {
                        const on = stage[STAGE_KEY[direction]].includes(signal.name);
                        const prevOn = index > 0 && stages[index - 1][STAGE_KEY[direction]].includes(signal.name);
                        return (
                          <Box
                            component="td"
                            key={index}
                            data-protocol-cell={on ? 'on' : 'off'}
                            aria-label={readOnly ? `${signal.name} @ ${index}` : undefined}
                            sx={{ width: CELL, height: CELL - 6, p: 0.25, cursor: readOnly ? 'default' : 'pointer' }}
                          >
                            {/* The button fills the cell; the cell itself keeps its place in the table.
                                Read-only, the box has no role, so the name sits on the cell instead. */}
                            <Box
                              {...buttonProps(readOnly ? undefined : () => toggle(direction, signal.name, index))}
                              aria-pressed={readOnly ? undefined : on}
                              aria-label={readOnly ? undefined : `${signal.name} @ ${index}`}
                              sx={{
                                ...FOCUS_RING,
                                height: '100%',
                                borderRadius: 0.5,
                                border: 1,
                                // First on stage = solid cell, continuing stages = light cell; off cells show only a border.
                                borderColor: on ? 'primary.main' : 'divider',
                                bgcolor: on ? (prevOn ? 'probe.bgSelected' : 'primary.main') : 'transparent',
                              }}
                            />
                          </Box>
                        );
                      })}
                    </Box>
                  ))}
                </Box>
              </Box>
            </Box>
          )}
        </Panel>

        <Panel
          title={t('protocols.editor.bits')}
          meta={`${t('protocols.editor.signalCount', { count: signals.length })} · ${directionLabel}`}
          sx={{ flex: '1 1 320px' }}
          actions={
            !readOnly && signals.length < 8 ? (
              <Button variant="outlined" color="inherit" onClick={() => addSignal(direction)}>
                {t('protocols.editor.addSignal')}
              </Button>
            ) : undefined
          }
        >
          {signals.map((signal, sIndex) => (
            <Stack
              key={`${direction}-${sIndex}`}
              direction="row"
              spacing={1}
              alignItems="center"
              data-protocol-bit={signal.name}
              sx={{ minHeight: 36, borderBottom: 1, borderColor: 'divider', '&:last-of-type': { borderBottom: 0 } }}
            >
              {readOnly ? (
                <>
                  <Typography variant="caption" color="text.secondary" sx={{ width: 24 }}>
                    b{signal.bit}
                  </Typography>
                  <Typography variant="body2" fontWeight={700} fontFamily={MONO_FONT} sx={{ width: 84 }} noWrap>
                    {signal.name}
                  </Typography>
                  <Typography variant="caption" color="text.secondary" noWrap sx={{ flex: 1, minWidth: 0 }}>
                    {[behaviorLabel(signal.behavior), signal.role ? roleLabel(signal.role) : null].filter(Boolean).join(' · ')}
                  </Typography>
                </>
              ) : (
                <>
                  <TextField
                    type="number"
                    value={signal.bit}
                    inputProps={{ min: 0, max: 7, 'aria-label': t('protocols.editor.bit') }}
                    sx={{ width: 56, flex: 'none' }}
                    onChange={(e) => setSignal(direction, sIndex, { bit: Math.max(0, Math.min(7, Number(e.target.value) || 0)) })}
                  />
                  <TextField
                    value={signal.name}
                    inputProps={{ style: { fontFamily: MONO_FONT }, 'aria-label': t('protocols.editor.signal') }}
                    sx={{ width: 84, flex: 'none' }}
                    onChange={(e) => setSignal(direction, sIndex, { name: e.target.value.trim() })}
                  />
                  <TextField
                    select
                    value={signal.behavior}
                    inputProps={{ 'aria-label': t('protocols.editor.behavior') }}
                    sx={{ flex: 1, minWidth: 0 }}
                    onChange={(e) => setSignal(direction, sIndex, { behavior: e.target.value })}
                  >
                    {SIGNAL_BEHAVIORS.map((b) => (
                      <MenuItem key={b} value={b}>
                        {behaviorLabel(b)}
                      </MenuItem>
                    ))}
                  </TextField>
                  <TextField
                    select
                    value={signal.role ?? ''}
                    inputProps={{ 'aria-label': t('protocols.editor.role') }}
                    sx={{ flex: 1, minWidth: 0 }}
                    onChange={(e) => setSignal(direction, sIndex, { role: (e.target.value || null) as ProtocolSignal['role'] })}
                  >
                    <MenuItem value="">{t('protocols.editor.none')}</MenuItem>
                    {SIGNAL_ROLES.map((r) => (
                      <MenuItem key={r} value={r}>
                        {roleLabel(r)}
                      </MenuItem>
                    ))}
                  </TextField>
                  <Tooltip title={t('protocols.editor.removeSignal')}>
                    <IconButton onClick={() => removeSignal(direction, sIndex)}>
                      <CloseIcon fontSize="small" />
                    </IconButton>
                  </Tooltip>
                </>
              )}
            </Stack>
          ))}
        </Panel>
      </Box>

      {/* Stage table: number, name, signal combination (robot / equipment) and a right-aligned timeout per row. Add and remove stage sit in the panel header. */}
      <Panel
        title={t('protocols.editor.stages')}
        actions={
          readOnly ? undefined : (
            <Stack direction="row" spacing={1}>
              <Button variant="outlined" color="inherit" disabled={stages.length === 0} onClick={removeLastStage}>
                {t('protocols.editor.removeStage')}
              </Button>
              <Button variant="outlined" color="inherit" onClick={addStage}>
                {t('protocols.editor.addStage')}
              </Button>
            </Stack>
          )
        }
      >
        <Stack direction="row" spacing={1.5} sx={{ py: 0.75, borderBottom: 1, borderColor: 'divider' }}>
          <Typography variant="caption" color="text.secondary" sx={{ width: 20, textAlign: 'right' }}>
            #
          </Typography>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
            {t('protocols.editor.stage')}
          </Typography>
          <Typography variant="caption" color="text.secondary" sx={{ width: ACTION_WIDTH, flex: 'none' }}>
            {t('protocols.editor.action')}
          </Typography>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 2 }}>
            {t('protocols.editor.combo')}
          </Typography>
          <Typography variant="caption" color="text.secondary" sx={{ width: 110, textAlign: 'right' }}>
            {t('protocols.editor.timeout')}
          </Typography>
        </Stack>
        {stages.map((stage, index) => (
          <Stack
            key={index}
            direction="row"
            spacing={1.5}
            alignItems="center"
            data-protocol-stage={index}
            sx={{ minHeight: 36, borderBottom: 1, borderColor: 'divider', '&:last-of-type': { borderBottom: 0 } }}
          >
            <Typography variant="caption" color="text.secondary" sx={{ width: 20, textAlign: 'right' }}>
              {index}
            </Typography>
            {readOnly ? (
              <Typography variant="body2" sx={{ flex: 1, minWidth: 0 }} noWrap>
                {stageName(stage.name)}
              </Typography>
            ) : (
              <TextField
                value={stage.name}
                inputProps={{ 'aria-label': `${t('protocols.editor.stage')} ${index}` }}
                sx={{ flex: 1, minWidth: 0 }}
                onChange={(e) => setStage(index, { name: e.target.value })}
              />
            )}
            {readOnly ? (
              <Typography variant="body2" color={stage.action ? undefined : 'probe.textFaint'} noWrap sx={{ width: ACTION_WIDTH, flex: 'none' }}>
                {stage.action ? actionLabel(stage.action) : '—'}
              </Typography>
            ) : (
              <TextField
                select
                value={stage.action ?? ''}
                inputProps={{ 'aria-label': `${t('protocols.editor.action')} ${index}` }}
                sx={{ width: ACTION_WIDTH, flex: 'none' }}
                onChange={(e) => setStage(index, { action: (e.target.value || null) as ProtocolStage['action'] })}
              >
                <MenuItem value="">{t('protocols.editor.none')}</MenuItem>
                {STAGE_ACTIONS.map((a) => (
                  <MenuItem key={a} value={a}>
                    {actionLabel(a)}
                  </MenuItem>
                ))}
              </TextField>
            )}
            <Typography variant="caption" color="text.secondary" fontFamily={MONO_FONT} noWrap sx={{ flex: 2, minWidth: 0 }}>
              {stage.output.length ? stage.output.join(' · ') : 'OFF'} / {stage.expect.length ? stage.expect.join(' · ') : 'OFF'}
            </Typography>
            {/* Header reads "timeout" and values read "10 s"; the edit field carries the unit as an adornment. */}
            {readOnly ? (
              <Typography variant="body2" fontWeight={600} sx={{ width: 110, textAlign: 'right' }}>
                {stage.timeout_s} s
              </Typography>
            ) : (
              <TextField
                value={stage.timeout_s}
                slotProps={{
                  htmlInput: { inputMode: 'numeric', 'aria-label': t('protocols.editor.timeout') },
                  input: { endAdornment: unitAdornment('s') },
                }}
                sx={{ width: 110, flex: 'none' }}
                onChange={(e) => setStage(index, { timeout_s: Math.max(1, Math.trunc(Number(e.target.value)) || 1) })}
              />
            )}
          </Stack>
        ))}
      </Panel>
    </Stack>
  );
}

/**
 * One panel: a header line (title, meta, actions on the right) over a divider, then the body. No
 * border or tinted strip: the panels already sit inside the detail card, so spacing between them
 * does the separating.
 */
function Panel({
  title,
  meta,
  actions,
  sx,
  children,
}: {
  title: string;
  meta?: string;
  actions?: ReactNode;
  sx?: SxProps<Theme>;
  children: ReactNode;
}) {
  return (
    <Box sx={[{ minWidth: 0 }, ...(Array.isArray(sx) ? sx : [sx])]}>
      <Stack
        direction="row"
        alignItems="center"
        spacing={1}
        sx={{ py: 0.5, minHeight: 40, borderBottom: 1, borderColor: 'divider' }}
      >
        {/* The title never wraps mid-word; when narrow, the meta shrinks first. */}
        <Typography variant="subtitle2" noWrap sx={{ flex: 'none' }}>
          {title}
        </Typography>
        {meta ? (
          <Typography variant="caption" color="text.secondary" noWrap sx={{ flex: 1, minWidth: 0 }}>
            {meta}
          </Typography>
        ) : (
          <Box sx={{ flex: 1 }} />
        )}
        {actions}
      </Stack>
      {children}
    </Box>
  );
}
