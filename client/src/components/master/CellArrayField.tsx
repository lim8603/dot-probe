import { useMemo, useState } from 'react';
import {
  Box,
  ButtonBase,
  Chip,
  FormControlLabel,
  IconButton,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Add, Remove } from '../icons';
import {
  type CellArray,
  MAX_DIM,
  cellsByLevel,
  resizeCellArray,
  resizeList,
  setCellMode,
  summarizeCellArray,
  updateCell,
} from './cellArray';
import { directionOf, formatOffset } from './equipmentPortList';
import { PortDirectionField, PortOffsetField } from './portFields';

const DIMS = ['rows', 'cols', 'levels'] as const;
type Dim = (typeof DIMS)[number];

/**
 * 셀 배열 조각 (디자인 A 판단 D · ADR-066 Amendment 1 · 시안 #191) — 로봇 「적재 자리」와
 * 설비 타입 「포트 배열」이 같은 조각을 쓴다.
 *
 * 행 · 열 · 단은 스테퍼(－ / 숫자 칸 / ＋)로만 늘고 준다 — 개별 셀 삭제 UI 는 없다. 격자
 * 썸네일은 **키 그대로** 보이고(별칭이 키를 가리면 표에서 못 찾는다), 셀을 누르면 아래
 * 한 줄에서 별칭과 「사용」 여부를 고친다. 비활성 셀은 빗금 + 점선 테두리 + 취소선 +
 * 글자로 말한다 — 빗금 하나는 24px 에서 회색 판처럼 보인다(디자인 판단 #191).
 *
 * `cellKind="port"` 는 **설비 타입의 포트 배열**이다 — 칸마다 방향과 오프셋을 더 선언하고
 * (ADR-066 Amendment 4 결정 24), 그 값이 개체 등록 때 그 개체의 포트로 복사된다. 로봇
 * 「적재 자리」에는 두 값이 뜻이 없어 칸도 서지 않는다(규칙 24 · 30).
 */
export default function CellArrayField({
  value,
  onChange,
  readOnly = false,
  cellKind = 'slot',
}: {
  value: CellArray;
  onChange?: (next: CellArray) => void;
  readOnly?: boolean;
  /** `port` = 설비 타입의 포트 배열(방향 · 오프셋을 함께 선언한다). */
  cellKind?: 'slot' | 'port';
}) {
  const { t } = useTranslation('solution');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const summary = summarizeCellArray(value);
  const levels = useMemo(() => cellsByLevel(value), [value]);
  const selected = value.cells.find((c) => c.id === selectedId) ?? null;
  const editable = !readOnly && !!onChange;
  const isPort = cellKind === 'port';
  const isList = value.mode === 'list';
  // 하나씩 배열은 열(= 포트 수) 하나만 움직인다 — 행 · 단은 늘 1 이다(TASK-187 S1).
  const dims: readonly Dim[] = isList ? ['cols'] : DIMS;
  const dimLabel = (dim: Dim) => (isList ? t('cellArray.ports') : t(`cellArray.${dim}`));

  const setDim = (dim: Dim, raw: number) => {
    if (!onChange) return;
    if (isList) {
      onChange(resizeList(value, raw));
      return;
    }
    const next = { rows: value.rows, cols: value.cols, levels: value.levels };
    next[dim] = Math.max(0, Math.min(MAX_DIM, Math.floor(raw)));
    // 0 은 셋이 함께다 — 한 축만 0 이면 서버가 「선언만 있고 셀 없음」으로 거절한다.
    if (next[dim] === 0) onChange(resizeCellArray(value, 0, 0, 0));
    else if (value.rows === 0 || value.cols === 0 || value.levels === 0) {
      onChange(resizeCellArray(value, 1, 1, 1));
    } else onChange(resizeCellArray(value, next.rows, next.cols, next.levels));
  };

  return (
    <Stack spacing={1} data-testid="cell-array-field">
      {editable && (
        <Stack direction="row" spacing={1.5} flexWrap="wrap" useFlexGap alignItems="center">
          {isPort && (
            // 셀 구조 = 행 · 열 · 단 · 끄면 하나씩(P1 …). 토글이 상태를 말한다 — 옆에 상태
            // 글자를 두지 않는다(디자인 4차 M11).
            <FormControlLabel
              control={
                <Switch
                  size="small"
                  checked={!isList}
                  onChange={(e) => onChange?.(setCellMode(value, e.target.checked ? 'grid' : 'list'))}
                  slotProps={{ input: { role: 'switch', 'aria-label': t('cellArray.cellMode') } }}
                />
              }
              label={t('cellArray.cellMode')}
            />
          )}
          {dims.map((dim) => (
            // 스테퍼 = 시안의 「－ | 숫자 | 단위 | ＋」 한 덩어리 — 숫자 칸에 직접 적어도 된다.
            <Stack
              key={dim}
              direction="row"
              alignItems="center"
              sx={{ border: 1, borderColor: 'divider', borderRadius: 1, overflow: 'hidden' }}
            >
              <IconButton
                size="small"
                aria-label={isList ? t('cellArray.remove.ports') : t(`cellArray.remove.${dim}`)}
                onClick={() => setDim(dim, value[dim] - 1)}
                disabled={value[dim] === 0}
                sx={{ borderRadius: 0 }}
              >
                <Remove fontSize="inherit" />
              </IconButton>
              <TextField
                size="small"
                variant="standard"
                value={value[dim]}
                onChange={(e) => {
                  const n = Number(e.target.value);
                  if (Number.isInteger(n)) setDim(dim, n);
                }}
                slotProps={{
                  input: { disableUnderline: true },
                  htmlInput: {
                    inputMode: 'numeric',
                    'aria-label': dimLabel(dim),
                    'data-testid': `cell-array-${isList ? 'ports' : dim}`,
                    sx: { width: 30, textAlign: 'center', fontWeight: 600, py: 0.25 },
                  },
                }}
              />
              <Typography variant="caption" color="text.secondary" sx={{ px: 0.75 }}>
                {dimLabel(dim)}
              </Typography>
              <IconButton
                size="small"
                aria-label={isList ? t('cellArray.add.ports') : t(`cellArray.add.${dim}`)}
                onClick={() => setDim(dim, value[dim] + 1)}
                disabled={value[dim] >= MAX_DIM}
                sx={{ borderRadius: 0 }}
              >
                <Add fontSize="inherit" />
              </IconButton>
            </Stack>
          ))}
        </Stack>
      )}
      <Typography variant="caption" color="text.secondary">
        {summary.count === 0
          ? t('cellArray.none')
          : (isList
              ? t('cellArray.summaryList', { count: summary.count })
              : t('cellArray.summary', {
                  count: summary.count,
                  rows: value.rows,
                  cols: value.cols,
                  levels: value.levels,
                })) +
            (summary.disabled > 0 ? ` · ${t('cellArray.disabledCount', { count: summary.disabled })}` : '')}
      </Typography>
      {summary.count === 0 && editable && (
        <Typography variant="caption" color="text.disabled">
          {t('cellArray.empty')}
        </Typography>
      )}
      {summary.count > 0 && (
        <Stack direction="row" spacing={2} flexWrap="wrap" useFlexGap alignItems="flex-start">
          {levels.map((cells, level) => (
            <Box key={level}>
              {value.levels > 1 && (
                <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.25 }}>
                  {t('cellArray.levelLabel', { level: level + 1 })}
                </Typography>
              )}
              <Box
                sx={{
                  display: 'grid',
                  gridTemplateColumns: `repeat(${value.cols}, 46px)`,
                  gap: 0.5,
                }}
                role="group"
                aria-label={t('cellArray.levelLabel', { level: level + 1 })}
              >
                {cells.map((cell) => {
                  const isSelected = cell.id === selectedId;
                  // 격자 칸은 키만 보인다 — 나머지는 툴팁이 말한다(46×30 에 더 들어가지 않는다).
                  const tip = [
                    cell.label ? `${cell.id} · ${cell.label}` : cell.id,
                    ...(isPort ? [t(`port.directionOption.${directionOf(cell.direction)}`)] : []),
                    ...(isPort && cell.offset ? [formatOffset(cell.offset) ?? ''] : []),
                    ...(cell.enabled ? [] : [t('cellArray.disabledText')]),
                  ].join(' · ');
                  return (
                    <ButtonBase
                      key={cell.id}
                      onClick={() => setSelectedId(isSelected ? null : cell.id)}
                      aria-label={cell.enabled ? cell.id : `${cell.id} ${t('cellArray.disabledText')}`}
                      aria-pressed={isSelected}
                      title={tip}
                      sx={{
                        height: 30,
                        border: 1,
                        borderColor: isSelected ? 'primary.main' : cell.label ? 'text.secondary' : 'divider',
                        // 비활성 = 점선 테두리 + 빗금 + 취소선 — 색만으로 말하지 않는다(WCAG).
                        borderStyle: cell.enabled ? 'solid' : 'dashed',
                        outline: isSelected ? '2px solid' : 'none',
                        outlineColor: 'primary.main',
                        borderRadius: 0.75,
                        fontSize: 10.5,
                        fontFamily: 'monospace',
                        color: cell.enabled ? 'text.primary' : 'text.disabled',
                        textDecoration: cell.enabled ? 'none' : 'line-through',
                        bgcolor: cell.enabled ? 'background.paper' : 'transparent',
                        backgroundImage: cell.enabled
                          ? 'none'
                          : 'repeating-linear-gradient(135deg, transparent 0 4px, rgba(128,128,128,.25) 4px 6px)',
                      }}
                    >
                      {cell.id}
                    </ButtonBase>
                  );
                })}
              </Box>
            </Box>
          ))}
        </Stack>
      )}
      {summary.count > 0 && !selected && (
        <Typography variant="caption" color="text.disabled">
          {t(isPort ? 'cellArray.pickHintPort' : 'cellArray.pickHint')}
        </Typography>
      )}
      {selected && (
        <Stack spacing={1} data-testid="cell-array-selected">
          <Stack direction="row" spacing={1.5} alignItems="center" flexWrap="wrap" useFlexGap>
            <Chip size="small" label={selected.id} sx={{ fontFamily: 'monospace' }} />
            <TextField
              size="small"
              label={t('cellArray.label')}
              value={selected.label ?? ''}
              onChange={(e) => onChange?.(updateCell(value, selected.id, { label: e.target.value || null }))}
              disabled={!editable}
              helperText={editable ? t('cellArray.labelHelp') : undefined}
              sx={{ minWidth: 200 }}
            />
            <FormControlLabel
              control={
                <Switch
                  size="small"
                  checked={selected.enabled}
                  onChange={(e) => onChange?.(updateCell(value, selected.id, { enabled: e.target.checked }))}
                  disabled={!editable}
                />
              }
              label={selected.enabled ? t('cellArray.enabled') : t('cellArray.disabledText')}
            />
          </Stack>
          {/* 포트 칸의 둘째 층 — 방향 · 오프셋. 첫 층과 갈라 두는 이유는 칸이 여섯이
              되면 좁은 폼에서 줄이 엉키기 때문이다(별칭이 오프셋 사이에 끼어든다). */}
          {isPort && (
            <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
              <PortDirectionField
                value={selected.direction}
                onChange={(next) => onChange?.(updateCell(value, selected.id, { direction: next }))}
                disabled={!editable}
              />
              <PortOffsetField
                value={selected.offset}
                onChange={(next) => onChange?.(updateCell(value, selected.id, { offset: next }))}
                disabled={!editable}
              />
            </Stack>
          )}
        </Stack>
      )}
    </Stack>
  );
}
