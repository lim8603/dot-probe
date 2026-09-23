import { type ReactNode } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import { fs } from '../../theme/tokens';

/**
 * 속성 카드 한 행 — 라벨은 왼쪽 고정 폭, 값은 오른쪽 끝을 한 세로선에 맞춘다(규칙 36 · 디자인
 * 4차 M8 · M16). 설비 속성 카드(96)와 편집기 카드(84)가 같은 조각을 쓴다 — 틀이 둘이 되지
 * 않게 폭만 프롭이다.
 */
export function CardRow({
  label,
  labelWidth = 96,
  children,
  testId,
}: {
  label: ReactNode;
  labelWidth?: number;
  children: ReactNode;
  testId?: string;
}) {
  return (
    <Stack direction="row" alignItems="center" spacing={1.5} sx={{ minHeight: 36 }} data-testid={testId}>
      <Typography component="div" sx={{ width: labelWidth, flex: 'none', fontSize: fs.label, color: 'text.secondary' }}>
        {label}
      </Typography>
      <Box sx={{ flex: 1, minWidth: 0, display: 'flex', alignItems: 'center', justifyContent: 'flex-end', textAlign: 'right' }}>
        {children}
      </Box>
    </Stack>
  );
}

/** 읽기 값 — 보조 색 한 단계(규칙 M8: 읽기 정보는 보조 색). */
export function CardValue({ children, dim = true }: { children: ReactNode; dim?: boolean }) {
  return (
    <Typography variant="body2" noWrap color={dim ? 'text.secondary' : 'text.primary'} sx={{ minWidth: 0 }}>
      {children}
    </Typography>
  );
}

/** 수치 칸의 단위 태그(규칙 25) — 입력 끝에 흐리게. */
export function UnitTag({ children }: { children: ReactNode }) {
  return (
    <Typography variant="caption" color="text.disabled" sx={{ flex: 'none', ml: 0.5 }}>
      {children}
    </Typography>
  );
}
