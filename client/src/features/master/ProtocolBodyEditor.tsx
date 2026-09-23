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
import { Close as CloseIcon } from '../../components/icons';
import {
  SIGNAL_BEHAVIORS,
  type ProtocolBody,
  type ProtocolSignal,
  type ProtocolStage,
} from './useProtocols';
import { MONO_FONT } from '../../theme/theme';
import { unitAdornment } from '../../components/master/withUnit';

type Direction = 'robot_to_equipment' | 'equipment_to_robot';

/** 방향 → 단계 안에서 그 방향의 신호가 사는 키. 로봇→설비는 출력, 설비→로봇은 기대. */
const STAGE_KEY: Record<Direction, 'output' | 'expect'> = {
  robot_to_equipment: 'output',
  equipment_to_robot: 'expect',
};

const CELL = 34;
const LABEL_WIDTH = 88;
/** 시퀀스 판 머리(제목 · 단계 수 · 방향 토글)가 한 줄에 드는 폭. */
const SEQUENCE_HEAD_WIDTH = 360;

export interface ProtocolBodyEditorProps {
  body: ProtocolBody;
  /** 미지정 = 읽기 전용(상세 카드). */
  onChange?: (next: ProtocolBody) => void;
}

/**
 * 규약 본문 판 (시안 `ProtocolMasterDetail` 2열 판) — 왼쪽 「단계 시퀀스」 = **Master 가 말한
 * "타이밍 차트"**(세로 = 신호, 가로 = 단계 0..n, 칸 = 그 단계에서 신호가 on 인지)를 **방향 한 벌씩**
 * 보이고, 오른쪽 「신호 · 비트 자리」가 같은 방향의 비트 표를 든다. 아래 「단계 설정」 표가 단계마다
 * 이름 · 신호 조합(로봇 / 설비) · 타임아웃을 한 줄로 든다. 저작도 같은 판에서 한다.
 *
 * 규칙 검증(비트 유일 · 이름 유일 · 없는 신호 참조)의 SSOT 는 서버(422)다 — 여기서는
 * 만들 수 없는 상태(같은 이름 두 번 토글)만 구조로 막는다.
 */
export default function ProtocolBodyEditor({ body, onChange }: ProtocolBodyEditorProps) {
  const { t } = useTranslation('solution');
  const readOnly = !onChange;
  // 방향은 한 번에 하나(시안) — 격자와 비트 표가 같은 방향을 본다.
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

  const signals = body.signals[direction];
  // 신호 거동은 저장값(원문)이 아니라 화면 낱말로 읽는다(F9).
  const behaviorLabel = (behavior: string) => t(`protocols.behavior.${behavior}`, { defaultValue: behavior });
  // 시퀀스 판이 단계를 다 보이는 폭 — 카드가 이보다 좁으면 비트 판이 아래 줄로 내려간다(F8).
  const sequenceWidth = Math.max(SEQUENCE_HEAD_WIDTH, LABEL_WIDTH + stages.length * CELL + 24);
  const directionLabel =
    direction === 'robot_to_equipment'
      ? t('protocols.direction.robot_to_equipment')
      : t('protocols.direction.equipment_to_robot');

  return (
    <Stack spacing={1.5} data-protocol-editor={readOnly ? 'readonly' : 'editable'}>
      {/* 두 판은 뷰포트가 아니라 카드 폭으로 나란히 선다 — 좁으면 비트 판이 아래 줄로(F8). */}
      <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1.5, alignItems: 'flex-start' }}>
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
            <Typography variant="caption" color="probe.textFaint" sx={{ display: 'block', p: 1.5 }}>
              {t('protocols.editor.empty')}
            </Typography>
          ) : (
            <Box sx={{ overflowX: 'auto', p: 1.5 }}>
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
                        <Tooltip title={`${index} · ${stage.name} · ${stage.timeout_s} s`}>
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
                            role={readOnly ? undefined : 'button'}
                            aria-pressed={readOnly ? undefined : on}
                            aria-label={`${signal.name} @ ${index}`}
                            data-protocol-cell={on ? 'on' : 'off'}
                            onClick={() => toggle(direction, signal.name, index)}
                            sx={{ width: CELL, height: CELL - 6, p: 0.25, cursor: readOnly ? 'default' : 'pointer' }}
                          >
                            <Box
                              sx={{
                                height: '100%',
                                borderRadius: 0.5,
                                border: 1,
                                // 켜진 첫 단계 = 진한 칸, 이어지는 단계 = 옅은 칸(시안) — 꺼진 칸은 테두리만.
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
              sx={{ px: 1.5, minHeight: 36, borderBottom: 1, borderColor: 'divider', '&:last-of-type': { borderBottom: 0 } }}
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
                    {behaviorLabel(signal.behavior)}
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

      {/* 단계 설정 — 한 줄에 번호 · 이름 · 신호 조합(로봇 / 설비) · 타임아웃(오른쪽 정렬). 「단계 추가」는 판 머리. */}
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
        <Stack direction="row" spacing={1.5} sx={{ px: 1.5, py: 0.75, borderBottom: 1, borderColor: 'divider' }}>
          <Typography variant="caption" color="text.secondary" sx={{ width: 20, textAlign: 'right' }}>
            #
          </Typography>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
            {t('protocols.editor.stage')}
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
            sx={{ px: 1.5, minHeight: 36, borderBottom: 1, borderColor: 'divider', '&:last-of-type': { borderBottom: 0 } }}
          >
            <Typography variant="caption" color="text.secondary" sx={{ width: 20, textAlign: 'right' }}>
              {index}
            </Typography>
            {readOnly ? (
              <Typography variant="body2" sx={{ flex: 1, minWidth: 0 }} noWrap>
                {stage.name}
              </Typography>
            ) : (
              <TextField
                value={stage.name}
                inputProps={{ 'aria-label': `${t('protocols.editor.stage')} ${index}` }}
                sx={{ flex: 1, minWidth: 0 }}
                onChange={(e) => setStage(index, { name: e.target.value })}
              />
            )}
            <Typography variant="caption" color="text.secondary" fontFamily={MONO_FONT} noWrap sx={{ flex: 2, minWidth: 0 }}>
              {stage.output.length ? stage.output.join(' · ') : 'OFF'} / {stage.expect.length ? stage.expect.join(' · ') : 'OFF'}
            </Typography>
            {/* 머리 「타임아웃」 + 값 「10 s」 · 편집 칸은 단위 셀(F13 · 규칙 25). */}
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

/** 판 하나 — 테두리 + 머리 띠(제목 · 메타 · 오른쪽 액션). 규약 본문의 세 판이 같은 꼴이다. */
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
    <Box sx={[{ border: 1, borderColor: 'divider', borderRadius: 1, minWidth: 0, overflow: 'hidden' }, ...(Array.isArray(sx) ? sx : [sx])]}>
      <Stack
        direction="row"
        alignItems="center"
        spacing={1}
        sx={{ px: 1.5, py: 1, minHeight: 44, bgcolor: 'probe.bgSubtle', borderBottom: 1, borderColor: 'divider' }}
      >
        {/* 제목은 글자 단위로 꺾이지 않는다 — 좁으면 메타가 먼저 줄어든다(F8). */}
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
