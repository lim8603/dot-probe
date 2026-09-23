import type { ReactNode } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import BrandMark from './BrandMark';

export interface EmptyStateProps {
  /** 한 줄 제목 — "무엇이 없는지". */
  title: string;
  /** 다음에 무엇을 하면 되는지. 없으면 제목만 보여준다. */
  description?: ReactNode;
  /** 브랜드 마크 대신 쓸 아이콘(맥락이 뚜렷할 때만). */
  icon?: ReactNode;
  /** 주 액션 버튼 등. */
  action?: ReactNode;
  /**
   * `page` = 화면 전체 / `dense` = 패널 안에 얇게 / `panel` = **이미 테두리가 있는
   * 카드 안**. panel 만 점선을 두르지 않는다 — 카드 테두리 안에 점선을 또 그리면
   * 이중 테두리가 되어 빈 상태가 아니라 오류 상자처럼 보인다.
   * `select` = 마스터-디테일의 **미선택 자리** — 64 px 원 안 아이콘 + 제목 한 줄뿐이다(요청 25 답 2).
   * `line` = 이미 제목이 선 목록 안 — 상자 · 마크 없이 흐린 글 한 줄(제목만).
   */
  variant?: 'page' | 'dense' | 'panel' | 'select' | 'line';
}

/**
 * 빈 상태 — 데이터가 0건일 때 여백 대신 놓는 공통 표면.
 *
 * 설치 직후의 화면은 대부분 비어 있다. 그때 아무것도 없는 흰 여백을 보여주면
 * "고장인가"와 "아직 안 넣었나"를 구분할 수 없다 — 그래서 **브랜드 마크 + 무엇이
 * 없는지 + 다음 행동**을 한 덩어리로 세운다. 점선 테두리는 "여기 들어올 것이
 * 있다"는 표시이고(AppShell 시안 `phWrap`), 마크는 이 화면이 살아 있다는 신호다.
 */
export default function EmptyState({
  title,
  description,
  icon,
  action,
  variant = 'page',
}: EmptyStateProps) {
  if (variant === 'select') {
    return (
      <Stack alignItems="center" justifyContent="center" sx={{ flex: 1, height: '100%', p: 5, textAlign: 'center' }}>
        <Box
          sx={{
            width: 64,
            height: 64,
            mb: 1.75,
            borderRadius: '50%',
            bgcolor: 'probe.bgSubtle',
            color: 'text.secondary',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            '& .MuiSvgIcon-root': { fontSize: 28 },
          }}
        >
          {icon ?? <BrandMark size={28} />}
        </Box>
        <Typography variant="h5" component="h3" color="text.secondary">
          {title}
        </Typography>
      </Stack>
    );
  }
  if (variant === 'line') {
    return (
      <Typography variant="body2" color="text.secondary" sx={{ px: 2, py: 2.5, textAlign: 'center' }}>
        {title}
      </Typography>
    );
  }
  const dense = variant === 'dense';
  const bordered = variant !== 'panel';
  return (
    <Stack
      alignItems="center"
      justifyContent="center"
      spacing={dense ? 1 : 1.5}
      sx={{
        textAlign: 'center',
        px: dense ? 2 : 5,
        py: dense ? 3 : 8,
        minHeight: dense ? 140 : 320,
        height: '100%',
        ...(bordered && { border: '1px dashed', borderColor: 'divider', borderRadius: 2.5 }),
        color: 'text.secondary',
      }}
    >
      <Box
        sx={{
          width: dense ? 44 : 64,
          height: dense ? 44 : 64,
          borderRadius: '50%',
          bgcolor: 'action.hover',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          mb: dense ? 0.5 : 1,
        }}
      >
        {icon ?? <BrandMark size={dense ? 22 : 30} />}
      </Box>
      <Typography variant={dense ? 'body2' : 'h6'} sx={{ fontWeight: 600 }}>
        {title}
      </Typography>
      {description && (
        <Typography variant="body2" color="probe.textFaint" sx={{ maxWidth: 360, lineHeight: 1.7 }}>
          {description}
        </Typography>
      )}
      {action && <Box sx={{ pt: dense ? 0.5 : 1 }}>{action}</Box>}
    </Stack>
  );
}
