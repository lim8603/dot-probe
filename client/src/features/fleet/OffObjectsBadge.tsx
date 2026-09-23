/**
 * 「지금 꺼진 것」 — 맵 좌하단 배지 → 팝오버 목록 (ADR-068 · 시안 회신 ⑥ · 질문 A).
 *
 * 운영 패널의 다섯째 절로 두지 않은 이유가 회신에 적혀 있다: 오버라이드는 **맵 위의
 * 그 객체와 짝지어** 읽어야 하고, 임무 · 주문 · 로봇 · 알람 넷으로 이미 찬 패널에
 * 다섯째를 더하면 「지금 이 순간」이 이력 목록으로 읽힌다.
 *
 * 수가 0이면 배지가 스스로 「설계값 그대로」가 되어 조용히 선다 — 지우지 않는 이유는
 * 그 상태 자체가 알아야 하는 사실이기 때문이다(아무것도 꺼져 있지 않다).
 */
import { useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { Box, Divider, Paper, Popover, Stack, Typography, Button } from '@mui/material';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import type { OverrideKind, SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';
import { formatDateTime } from '../../lib/dateFormat';

export interface OffObjectsBadgeProps {
  /** 오버라이드 전체 — 되살린 것도 포함한다. 목록은 꺼진 것만 그린다. */
  rows: readonly SolutionOverride[];
  /** 매니저 이상인가 — 행의 「되돌리기」를 가른다(읽기는 전 역할). */
  canWrite: boolean;
  /** 객체 이름을 사람이 부르는 말로 — 오버레이를 아는 쪽이 넘긴다. */
  nameOf: (kind: OverrideKind, objectId: string) => string | null;
  onRevert: (kind: OverrideKind, objectId: string) => void;
  /** 목록에서 고르면 맵이 그 객체를 선택한다 — 짝지어 읽게 하는 자리. */
  onPick?: (kind: OverrideKind, objectId: string) => void;
}

const SLOT_SELECTOR = '[data-rewind-off-slot]';
const findSlot = () => document.querySelector<HTMLElement>(SLOT_SELECTOR);
/** 바가 뒤늦게 서는 것을 DOM 변화로 안다 — 렌더 안에서 상태를 고치지 않기 위해(react-hooks). */
function subscribeToDom(onChange: () => void) {
  const observer = new MutationObserver(onChange);
  observer.observe(document.body, { childList: true, subtree: true });
  return () => observer.disconnect();
}

export default function OffObjectsBadge({
  rows,
  canWrite,
  nameOf,
  onRevert,
  onPick,
}: OffObjectsBadgeProps) {
  const { t } = useTranslation('fleet');
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  // 자리 = 되감기 줄의 라이브 배지 옆(🧭 5차 · `RewindBar` 의 `data-rewind-off-slot`). 바는 라이브
  // 프레임이 온 뒤에 서므로 DOM 변화를 구독해 찾는다. 바가 없으면
  // 맵 좌하단에 그대로 선다 — 어느 자리든 `data-off-badge` 하나다.
  const slot = useSyncExternalStore(subscribeToDom, findSlot, () => null);

  // 꺼진 것만 센다 — 오버라이드는 끄기 전용이 아니어서(ADR-068 결정 1) 설계값이
  // 꺼진 객체를 되살린 행도 이 목록에 있다.
  const off = rows.filter((r) => !r.enabled);

  const pill = (
      <Paper
        elevation={3}
        data-off-badge={off.length}
        onClick={(e) => setAnchor(e.currentTarget)}
        role="button"
        tabIndex={0}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            setAnchor(e.currentTarget);
          }
        }}
        sx={{
          ...(slot
            ? { boxShadow: 'none' }
            : {
                // 바가 없을 때의 자리 — 미니맵이 좌하단을 쓰므로 그 위로.
                position: 'absolute',
                left: 12,
                bottom: 250,
                zIndex: 3,
              }),
          height: 25,
          px: '10px',
          flex: 'none',
          whiteSpace: 'nowrap',
          cursor: 'pointer',
          display: 'flex',
          alignItems: 'center',
          borderRadius: '13px',
          fontSize: '11.5px',
          fontWeight: 700,
          fontVariantNumeric: 'tabular-nums',
          bgcolor: 'transparent',
          // 값이 있으면 주황 실선(상태 축 — 낱말 「비활성화」가 뜻을 들고 색은 거든다) ·
          // 0 이면 회색 점선으로 조용히(평소가 이 상태다).
          ...(off.length > 0
            ? { color: 'warning.main', border: '1px solid', borderColor: 'warning.main' }
            : { color: 'text.secondary', border: '1px dashed', borderColor: 'text.disabled' }),
        }}
      >
        <span>
          {off.length > 0
            ? t('override.offPillCount', { count: off.length })
            : t('override.offListEmpty')}
        </span>
      </Paper>
  );

  return (
    <>
      {slot ? createPortal(pill, slot) : pill}

      <Popover
        open={anchor !== null}
        anchorEl={anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: 'top', horizontal: 'left' }}
        transformOrigin={{ vertical: 'bottom', horizontal: 'left' }}
        slotProps={{ paper: { sx: { width: 320, maxHeight: 360 } } }}
      >
        <Typography
          variant="caption"
          sx={{ px: 1.5, pt: 1.25, pb: 0.5, display: 'block', fontWeight: 700 }}
        >
          {t('override.offListTitle')}
        </Typography>
        <Divider />
        {off.length === 0 ? (
          <Box sx={{ p: 1.5 }}>
            <EmptyState variant="dense" title={t('override.offListEmpty')} />
          </Box>
        ) : (
          <Stack role="list" divider={<Divider />}>
            {off.map((row) => (
              <Stack
                key={`${row.kind}:${row.object_id}`}
                role="listitem"
                spacing={0.25}
                sx={{ px: 1.5, py: 1 }}
              >
                <Stack direction="row" alignItems="center" spacing={0.75}>
                  <Box
                    component="span"
                    sx={{
                      px: 0.625,
                      height: 17,
                      lineHeight: '17px',
                      borderRadius: 0.75,
                      fontSize: fs.micro,
                      fontWeight: 700,
                      bgcolor: 'action.selected',
                      color: 'text.secondary',
                      flex: 'none',
                    }}
                  >
                    {t(`override.kind.${row.kind}`, { defaultValue: row.kind })}
                  </Box>
                  <Typography
                    noWrap
                    sx={{
                      fontSize: fs.label,
                      fontWeight: 600,
                      flex: 1,
                      ...(onPick ? { cursor: 'pointer', textDecoration: 'underline' } : null),
                    }}
                    onClick={
                      onPick
                        ? () => {
                            onPick(row.kind as OverrideKind, row.object_id);
                            setAnchor(null);
                          }
                        : undefined
                    }
                  >
                    {nameOf(row.kind as OverrideKind, row.object_id) ?? row.object_id}
                  </Typography>
                  {canWrite && (
                    <Button
                      variant="text"
                      onClick={() => onRevert(row.kind as OverrideKind, row.object_id)}
                      sx={{ fontSize: fs.help, px: 0.5, minWidth: 0, flex: 'none' }}
                    >
                      {t('override.revert')}
                    </Button>
                  )}
                </Stack>
                {row.reason && (
                  <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                    {row.reason}
                  </Typography>
                )}
                {/* 누가 · 언제 — 이것이 「임시임」을 말하는 자리다(시안 회신 B). */}
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                  {t('override.setBy', {
                    who: row.changed_by_name ?? t('override.unknownWho'),
                    when: formatDateTime(row.changed_at),
                  })}
                </Typography>
              </Stack>
            ))}
          </Stack>
        )}
      </Popover>
    </>
  );
}
