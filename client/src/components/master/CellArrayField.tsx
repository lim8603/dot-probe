import { useState } from 'react';
import {
  Chip,
  FormControlLabel,
  IconButton,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Add, Close, Remove } from '../icons';
import {
  type CellArray,
  MAX_DIM,
  resizeCellArray,
  resizeList,
  setCellMode,
  summarizeCellArray,
  updateCell,
} from './cellArray';
import PortLayout from './PortLayout';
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
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const summary = summarizeCellArray(value);
  // 값은 **먼저 고른 칸**이 대표로 선다 — 고친 것은 고른 전부에 간다.
  const selected = value.cells.find((c) => c.id === selectedIds[0]) ?? null;
  const many = selectedIds.length > 1;
  /** 고른 칸들의 오프셋이 갈리는가 — 갈리면 대표값 대신 「여러 값」이 선다(🧭 2026-09-20 답 2). */
  const offsetMixed =
    many && new Set(selectedIds.map((id) => JSON.stringify(value.cells.find((c) => c.id === id)?.offset ?? null))).size > 1;
  /** 고른 칸 전부를 같은 값으로 고친다. */
  const patchSelected = (next: Parameters<typeof updateCell>[2]) =>
    onChange?.(selectedIds.reduce((arr, id) => updateCell(arr, id, next), value));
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
      {/* 「n칸 · r×c · 1단」 요약은 걷었다(🧭 6차 6) — 격자가 그 말을 한다. 남는 글은 격자가
          못 말하는 둘뿐이다: 자리가 없을 때, 꺼진 칸의 수. */}
      {(summary.count === 0 || summary.disabled > 0) && (
        <Typography variant="caption" color="text.secondary">
          {summary.count === 0
            ? t('cellArray.none')
            : t('cellArray.disabledCount', { count: summary.disabled })}
        </Typography>
      )}
      {summary.count > 0 && (
        // 표시는 설비 속성 · 편집기와 같은 조각이다(디자인 4차 M1 · M6) — 안내 문장 없이 칸이 말한다.
        <PortLayout
          geometry={value}
          selectedIds={selectedIds}
          onSelectionChange={setSelectedIds}
          showHelp={editable}
          showDirection={isPort}
          testId="cell-array-layout"
        />
      )}
      {selected && (
        <Stack spacing={1} data-testid="cell-array-selected">
          <Stack direction="row" spacing={1.5} alignItems="center" flexWrap="wrap" useFlexGap>
            <Chip
              size="small"
              label={many ? t('cellArray.selectedCount', { count: selectedIds.length }) : selected.id}
              sx={{ fontFamily: 'monospace' }}
            />
            {/* 선택 해제 ✕(🧭 6차 7) — 같은 칸을 다시 누르는 길은 눈에 보이지 않았다. */}
            <IconButton size="small" aria-label={t('cellArray.deselect')} onClick={() => setSelectedIds([])}>
              <Close fontSize="inherit" />
            </IconButton>
            {/* 별칭은 칸마다 다른 이름이라 한꺼번에 덮어쓸 값이 아니다. 잠긴 칸은 「고칠 수 있을 것
                같은데 안 되는 칸」이라 사람이 사유를 찾게 만드니, 여럿을 골랐으면 행째로 걷는다 —
                한 칸으로 돌아오면 행이 다시 서는 것이 그 순간의 설명이다(규약 §6). */}
            {!many && (
              <TextField
                size="small"
                label={t('cellArray.label')}
                value={selected.label ?? ''}
                onChange={(e) => patchSelected({ label: e.target.value || null })}
                disabled={!editable}
                sx={{ minWidth: 200 }}
              />
            )}
            <FormControlLabel
              control={
                <Switch
                  size="small"
                  checked={selected.enabled}
                  onChange={(e) => patchSelected({ enabled: e.target.checked })}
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
                onChange={(next) => patchSelected({ direction: next })}
                disabled={!editable}
              />
              <PortOffsetField
                value={selected.offset}
                mixed={offsetMixed}
                onChange={(next) => patchSelected({ offset: next })}
                disabled={!editable}
              />
            </Stack>
          )}
        </Stack>
      )}
    </Stack>
  );
}
