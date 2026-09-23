import { Box, Button, IconButton, MenuItem, Stack, TextField, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Close as CloseIcon } from '../../components/icons';
import {
  SIGNAL_BEHAVIORS,
  type ProtocolBody,
  type ProtocolSignal,
  type ProtocolStage,
} from './useProtocols';
import { MONO_FONT } from '../../theme/theme';

type Direction = 'robot_to_equipment' | 'equipment_to_robot';

/** 방향 → 단계 안에서 그 방향의 신호가 사는 키. 로봇→설비는 출력, 설비→로봇은 기대. */
const STAGE_KEY: Record<Direction, 'output' | 'expect'> = {
  robot_to_equipment: 'output',
  equipment_to_robot: 'expect',
};

const CELL = 34;
const LABEL_WIDTH = 190;

export interface ProtocolBodyEditorProps {
  body: ProtocolBody;
  /** 미지정 = 읽기 전용(상세 카드). */
  onChange?: (next: ProtocolBody) => void;
}

/**
 * 단계 시퀀스 격자 (시안 `ProtocolMasterDetail` §단계 시퀀스) — **Master 가 말한
 * "타이밍 차트"**: 세로 = 신호(방향 2벌), 가로 = 단계 0..n, 칸 = 그 단계에서 신호가
 * on 인지. 저작도 같은 격자에서 한다(칸 토글 · 단계 이름/타임아웃 · 신호 이름/비트).
 *
 * 규칙 검증(비트 유일 · 이름 유일 · 없는 신호 참조)의 SSOT 는 서버(422)다 — 여기서는
 * 만들 수 없는 상태(같은 이름 두 번 토글)만 구조로 막는다.
 */
export default function ProtocolBodyEditor({ body, onChange }: ProtocolBodyEditorProps) {
  const { t } = useTranslation('solution');
  const readOnly = !onChange;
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
    // 이름을 바꾸면 그 이름을 든 단계도 따라간다 — 이름은 단계가 참조하는 키다.
    const renamed = patch.name !== undefined && patch.name !== before.name;
    const key = STAGE_KEY[direction];
    emit({
      signals: { ...body.signals, [direction]: list.map((s, i) => (i === index ? after : s)) },
      stages: renamed
        ? stages.map((st) => ({
            ...st,
            [key]: st[key].map((n) => (n === before.name ? after.name : n)),
          }))
        : stages,
    });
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
    const key = STAGE_KEY[direction];
    emit({
      signals: { ...body.signals, [direction]: list.filter((_, i) => i !== index) },
      stages: stages.map((st) => ({ ...st, [key]: st[key].filter((n) => n !== name) })),
    });
  };

  const addStage = () =>
    emit({
      ...body,
      stages: [...stages, { name: `${t('protocols.editor.stage')} ${stages.length}`, expect: [], output: [], timeout_s: 30 }],
    });

  const removeLastStage = () => emit({ ...body, stages: stages.slice(0, -1) });

  const renderDirection = (direction: Direction) => {
    const signals = body.signals[direction];
    return (
      <>
        <Box
          component="tr"
          data-protocol-direction={direction}
          sx={{ '& > td': { pt: 1.5, pb: 0.5, borderBottom: 0 } }}
        >
          <Box component="td" colSpan={stages.length + 1}>
            <Stack direction="row" alignItems="center" spacing={1}>
              <Typography variant="caption" fontWeight={700} color="text.secondary">
                {t(`protocols.editor.${direction === 'robot_to_equipment' ? 'robotToEquipment' : 'equipmentToRobot'}`)}
                {' · '}
                {t('protocols.editor.signalCount', { count: signals.length })}
              </Typography>
              {!readOnly && signals.length < 8 && (
                <Button size="small" variant="text" sx={{ textTransform: 'none', minWidth: 0 }} onClick={() => addSignal(direction)}>
                  {t('protocols.editor.addSignal')}
                </Button>
              )}
            </Stack>
          </Box>
        </Box>
        {signals.map((signal, sIndex) => (
          <Box component="tr" key={`${direction}-${sIndex}`} data-protocol-signal={signal.name}>
            <Box component="td" sx={{ pr: 1, py: 0.25, width: LABEL_WIDTH }}>
              {readOnly ? (
                <Stack direction="row" spacing={1} alignItems="baseline">
                  <Typography variant="body2" fontFamily={MONO_FONT}>{signal.name}</Typography>
                  <Typography variant="caption" color="text.disabled">
                    b{signal.bit} · {signal.behavior}
                  </Typography>
                </Stack>
              ) : (
                <Stack direction="row" spacing={0.5} alignItems="center">
                  <TextField
                    size="small"
                    value={signal.name}
                    inputProps={{ style: { fontFamily: MONO_FONT, fontSize: 12, padding: '4px 6px' }, 'aria-label': t('protocols.editor.signal') }}
                    sx={{ width: 84 }}
                    onChange={(e) => setSignal(direction, sIndex, { name: e.target.value.trim() })}
                  />
                  <TextField
                    size="small"
                    type="number"
                    value={signal.bit}
                    inputProps={{ min: 0, max: 7, style: { fontSize: 12, padding: '4px 6px' }, 'aria-label': t('protocols.editor.bit') }}
                    sx={{ width: 52 }}
                    onChange={(e) => setSignal(direction, sIndex, { bit: Math.max(0, Math.min(7, Number(e.target.value) || 0)) })}
                  />
                  <TextField
                    select
                    size="small"
                    value={signal.behavior}
                    inputProps={{ 'aria-label': t('protocols.editor.behavior') }}
                    SelectProps={{ sx: { fontSize: 11 } }}
                    sx={{ width: 118 }}
                    onChange={(e) => setSignal(direction, sIndex, { behavior: e.target.value })}
                  >
                    {SIGNAL_BEHAVIORS.map((b) => (
                      <MenuItem key={b} value={b} sx={{ fontSize: 12 }}>
                        {b}
                      </MenuItem>
                    ))}
                  </TextField>
                  <Tooltip title={t('protocols.editor.removeSignal')}>
                    <IconButton size="small" onClick={() => removeSignal(direction, sIndex)}>
                      <CloseIcon sx={{ fontSize: 14 }} />
                    </IconButton>
                  </Tooltip>
                </Stack>
              )}
            </Box>
            {stages.map((stage, index) => {
              const on = stage[STAGE_KEY[direction]].includes(signal.name);
              const prevOn = index > 0 && stages[index - 1][STAGE_KEY[direction]].includes(signal.name);
              return (
                <Box
                  component="td"
                  key={index}
                  role={readOnly ? undefined : 'button'}
                  aria-pressed={readOnly ? undefined : on}
                  aria-label={`${signal.name} @ ${index}`}
                  data-protocol-cell={on ? 'on' : 'off'}
                  onClick={() => toggle(direction, signal.name, index)}
                  sx={{
                    width: CELL,
                    height: CELL - 6,
                    p: 0.25,
                    cursor: readOnly ? 'default' : 'pointer',
                  }}
                >
                  <Box
                    sx={{
                      height: '100%',
                      borderRadius: 0.5,
                      bgcolor: on ? (prevOn ? 'primary.light' : 'primary.main') : 'action.hover',
                      opacity: on ? (prevOn ? 0.55 : 1) : 1,
                      borderLeft: on && !prevOn ? 3 : 0,
                      borderColor: 'primary.dark',
                    }}
                  />
                </Box>
              );
            })}
          </Box>
        ))}
      </>
    );
  };

  return (
    <Stack spacing={1} data-protocol-editor={readOnly ? 'readonly' : 'editable'}>
      {stages.length === 0 && (
        <Typography variant="caption" color="text.disabled">
          {t('protocols.editor.empty')}
        </Typography>
      )}
      <Box sx={{ overflowX: 'auto' }}>
        <Box component="table" sx={{ borderCollapse: 'collapse', minWidth: LABEL_WIDTH + stages.length * CELL }}>
          <Box component="thead">
            <Box component="tr">
              <Box component="td" sx={{ width: LABEL_WIDTH }}>
                <Typography variant="caption" color="text.disabled">
                  {t('protocols.editor.signal')} ＼ {t('protocols.editor.stage')} · {t('protocols.editor.stageCount', { count: stages.length })}
                </Typography>
              </Box>
              {stages.map((stage, index) => (
                <Box component="th" key={index} sx={{ width: CELL, p: 0.25, verticalAlign: 'bottom', fontWeight: 400 }}>
                  <Tooltip title={`${index} · ${stage.name} · ${stage.timeout_s}s`}>
                    <Typography variant="caption" display="block" textAlign="center" fontWeight={700}>
                      {index}
                    </Typography>
                  </Tooltip>
                </Box>
              ))}
            </Box>
          </Box>
          <Box component="tbody">
            {renderDirection('robot_to_equipment')}
            {renderDirection('equipment_to_robot')}
          </Box>
        </Box>
      </Box>

      {/* 단계 표 — 한 줄에 번호 · 이름 · 타임아웃 (시안 4-1: 11단계가 스크롤 없이 선다). */}
      <Stack spacing={0.25} sx={{ mt: 1 }}>
        {stages.map((stage, index) => (
          <Stack key={index} direction="row" spacing={1} alignItems="center" data-protocol-stage={index}>
            <Typography variant="caption" fontWeight={700} sx={{ width: 20, textAlign: 'right' }}>
              {index}
            </Typography>
            {readOnly ? (
              <>
                <Typography variant="body2" sx={{ flex: 1 }} noWrap>
                  {stage.name}
                </Typography>
                <Typography variant="caption" color="text.secondary" fontFamily={MONO_FONT} noWrap sx={{ flex: 2 }}>
                  {stage.expect.length ? `← ${stage.expect.join('+')}` : '← ALL_OFF'}
                  {'  '}
                  {stage.output.length ? `→ ${stage.output.join('+')}` : '→ ALL_OFF'}
                </Typography>
                <Typography variant="caption" sx={{ width: 56, textAlign: 'right' }}>
                  {stage.timeout_s}s
                </Typography>
              </>
            ) : (
              <>
                <TextField
                  size="small"
                  value={stage.name}
                  inputProps={{ style: { fontSize: 12, padding: '4px 6px' }, 'aria-label': `${t('protocols.editor.stage')} ${index}` }}
                  sx={{ flex: 1 }}
                  onChange={(e) => setStage(index, { name: e.target.value })}
                />
                <TextField
                  size="small"
                  type="number"
                  value={stage.timeout_s}
                  label={t('protocols.editor.timeout')}
                  inputProps={{ min: 1, style: { fontSize: 12, padding: '4px 6px' } }}
                  InputLabelProps={{ shrink: true, sx: { fontSize: 11 } }}
                  sx={{ width: 110 }}
                  onChange={(e) => setStage(index, { timeout_s: Math.max(1, Number(e.target.value) || 1) })}
                />
              </>
            )}
          </Stack>
        ))}
      </Stack>

      {!readOnly && (
        <Stack direction="row" spacing={1}>
          <Button size="small" variant="outlined" sx={{ textTransform: 'none' }} onClick={addStage}>
            {t('protocols.editor.addStage')}
          </Button>
          <Button size="small" variant="text" sx={{ textTransform: 'none' }} disabled={stages.length === 0} onClick={removeLastStage}>
            {t('protocols.editor.removeStage')}
          </Button>
        </Stack>
      )}
    </Stack>
  );
}
