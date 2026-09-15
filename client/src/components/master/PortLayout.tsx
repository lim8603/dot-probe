import { type ReactNode } from 'react';
import { Box, ButtonBase, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { DirIn, DirOut, SwapHoriz } from '../icons';
import { type CellArray, cellsByLevel } from './cellArray';
import { type PortDirection, type PortOffset, directionOf, formatOffset } from './equipmentPortList';

/** 한 칸이 화면에 보이는 값 — 출처는 자리마다 다르다(타입 칸 · 개체 포트 · 배치 포트). */
export interface PortView {
  label?: string | null;
  enabled: boolean;
  direction?: PortDirection | null;
  offset?: PortOffset | null;
}

/** 방향 글리프 — `icon-map` §4 `dir-in` · `dir-out` · `dir-both`. 뜻은 도형과 툴팁이 든다. */
export function PortDirectionGlyph({ direction }: { direction?: PortDirection | null }) {
  const { t } = useTranslation('solution');
  const d = directionOf(direction);
  const title = t(`port.directionOption.${d}`);
  const sx = { color: 'text.secondary', flex: 'none' } as const;
  if (d === 'In') return <DirIn fontSize="small" titleAccess={title} sx={sx} />;
  // `dir-out` = `dir-in` 과 같은 오른쪽 틀 + 반대 화살표 — MUI 기본형은 틀이 왼쪽이라 뒤집는다.
  if (d === 'Out') return <DirOut fontSize="small" titleAccess={title} sx={{ ...sx, transform: 'scaleX(-1)' }} />;
  return <SwapHoriz fontSize="small" titleAccess={title} sx={sx} />;
}

const HATCH = 'repeating-linear-gradient(135deg, transparent 0 4px, rgba(128,128,128,.25) 4px 6px)';

/**
 * 포트 표시 조각 — 디자인 4차 M1 · M4 · M6 · M10 (P1 「같은 대상은 한 조각」).
 *
 * 모드 둘 · 자리 셋: 셀 배열이 `grid` 면 단마다 격자 한 판, `list` 면 행 목록이다. 타입 추가 ·
 * 설비 속성 · 편집기가 이 조각 하나를 쓰고, 자리마다 다른 것은 **꼬리**(행 끝 — 편집기 = 접점
 * 노드 · 설비 속성 = 규약)뿐이다. 기하는 늘 타입의 셀 배열에서 온다 — 개체 포트는 위치를
 * 들지 않고 키가 타입 칸과 같다(ADR-066 결정 4).
 *
 * 꺼진 칸 = 점선 + 빗금 + ✕(격자) / 점선 + 취소선 + 「사용 안 함」(행) — 색만으로 말하지 않는다.
 * 고른 칸 = 강조색 채움(격자) / 강조 테두리(행). 고른 칸의 속성은 부르는 쪽이 **바로 아래**에 둔다.
 */
export default function PortLayout({
  geometry,
  viewOf,
  selectedId,
  onSelect,
  tailOf,
  dimOf,
  showDirection = true,
  testId,
  rowTestId,
}: {
  geometry: CellArray;
  /** 키 → 보이는 값. 없으면 칸 자체의 값(타입 추가)을 쓴다. */
  viewOf?: (id: string) => PortView | undefined;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  /** 행 끝에 붙는 것 — 행 목록에서만 선다. */
  tailOf?: (id: string) => ReactNode;
  /** 필터에 걸리지 않은 칸 — 흐리게(격자는 칸을 뺄 수 없다). */
  dimOf?: (id: string) => boolean;
  /** 로봇 적재 자리처럼 방향이 뜻이 없는 칸이면 끈다. */
  showDirection?: boolean;
  testId?: string;
  rowTestId?: string;
}) {
  const { t } = useTranslation('solution');
  const levels = cellsByLevel(geometry);
  const toggle = (id: string) => onSelect(id === selectedId ? null : id);
  const tipOf = (id: string, view: PortView) =>
    [
      view.label ? `${id} · ${view.label}` : id,
      ...(showDirection ? [t(`port.directionOption.${directionOf(view.direction)}`)] : []),
      ...(showDirection && view.offset ? [formatOffset(view.offset) ?? ''] : []),
      ...(view.enabled ? [] : [t('cellArray.disabledText')]),
    ].join(' · ');
  const nameOf = (id: string, off: boolean) => (off ? `${id} ${t('cellArray.disabledText')}` : id);

  if (geometry.mode === 'list') {
    return (
      <Stack spacing={0.5} data-testid={testId} data-mode="list">
        {levels.flat().map((cell) => {
          const view = viewOf?.(cell.id) ?? cell;
          const off = !view.enabled;
          const isSelected = cell.id === selectedId;
          const tail = tailOf?.(cell.id);
          return (
            <ButtonBase
              key={cell.id}
              data-testid={rowTestId}
              onClick={() => toggle(cell.id)}
              aria-pressed={isSelected}
              aria-label={nameOf(cell.id, off)}
              title={tipOf(cell.id, view)}
              disableRipple
              sx={{
                height: 32,
                px: 1,
                gap: 1,
                width: '100%',
                justifyContent: 'flex-start',
                borderRadius: 1.5,
                border: 1,
                borderStyle: off ? 'dashed' : 'solid',
                borderColor: isSelected ? 'primary.main' : 'divider',
                bgcolor: isSelected ? 'action.selected' : 'transparent',
                opacity: dimOf?.(cell.id) ? 0.4 : 1,
              }}
            >
              {showDirection && <PortDirectionGlyph direction={view.direction} />}
              <Typography
                sx={{
                  fontFamily: 'monospace',
                  fontSize: 12,
                  fontWeight: 600,
                  flex: 'none',
                  textDecoration: off ? 'line-through' : 'none',
                }}
              >
                {cell.id}
              </Typography>
              <Typography variant="body2" color="text.secondary" noWrap sx={{ flex: 1, minWidth: 0, textAlign: 'left' }}>
                {view.label ?? ''}
              </Typography>
              {off && (
                <Typography variant="caption" color="text.disabled" sx={{ flex: 'none' }}>
                  {t('cellArray.disabledText')}
                </Typography>
              )}
              {tail != null && <Box sx={{ flex: 'none', display: 'flex', alignItems: 'center' }}>{tail}</Box>}
            </ButtonBase>
          );
        })}
      </Stack>
    );
  }

  return (
    <Stack direction="row" spacing={2} flexWrap="wrap" useFlexGap alignItems="flex-start" data-testid={testId} data-mode="grid">
      {levels.map((cells, level) => (
        <Box key={level}>
          {geometry.levels > 1 && (
            <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.25 }}>
              {t('cellArray.levelLabel', { level: level + 1 })}
            </Typography>
          )}
          <Box
            role="group"
            aria-label={t('cellArray.levelLabel', { level: level + 1 })}
            sx={{ display: 'grid', gridTemplateColumns: `repeat(${geometry.cols}, 46px)`, gap: '5px' }}
          >
            {cells.map((cell) => {
              const view = viewOf?.(cell.id) ?? cell;
              const off = !view.enabled;
              const isSelected = cell.id === selectedId;
              return (
                <ButtonBase
                  key={cell.id}
                  data-testid={rowTestId}
                  onClick={() => toggle(cell.id)}
                  aria-pressed={isSelected}
                  aria-label={nameOf(cell.id, off)}
                  title={tipOf(cell.id, view)}
                  sx={{
                    height: 26,
                    gap: 0.25,
                    borderRadius: '6px',
                    border: 1,
                    borderStyle: off ? 'dashed' : 'solid',
                    borderColor: isSelected ? 'primary.main' : 'divider',
                    bgcolor: isSelected ? 'primary.main' : off ? 'transparent' : 'background.paper',
                    color: isSelected ? 'primary.contrastText' : off ? 'text.disabled' : 'text.primary',
                    backgroundImage: off && !isSelected ? HATCH : 'none',
                    fontSize: 10.5,
                    fontFamily: 'monospace',
                    opacity: dimOf?.(cell.id) ? 0.4 : 1,
                  }}
                >
                  {off && <span aria-hidden>✕</span>}
                  {cell.id}
                </ButtonBase>
              );
            })}
          </Box>
        </Box>
      ))}
    </Stack>
  );
}
