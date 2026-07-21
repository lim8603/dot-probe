import type { ReactNode } from 'react';
import { Divider, Paper, Stack, Typography } from '@mui/material';

export interface MasterDetailShellProps {
  /** 선택 행의 표시 이름 — 셸 헤더. */
  title: string;
  /** 헤더 아래 요약 행(가로 Stack) — 뷰별 필드 조합. */
  summary?: ReactNode;
  /** 요약과 하위 목록 사이의 자유 슬롯 (예: 능력 Chip 행, 비고). */
  extra?: ReactNode;
  /** Divider 아래 본문 — 인스턴스 하위 목록 패널 또는 대체 안내. */
  children: ReactNode;
}

/**
 * Pattern B 마스터-디테일 셸 (#104 클라 공통화 — 세션 로그 #088~#090 이월분).
 *
 * Robots/Payloads 가 복제하던 선택-행 상세 골격(Paper + 제목 + 요약 Stack +
 * Divider + 하위 패널)을 흡수한다. 선택 여부(`selected && …`)는 종전대로
 * 호출자가 감싼다 — 선택 해제 시 셸 자체가 사라지는 것이 패턴의 의미다.
 */
export default function MasterDetailShell({
  title,
  summary,
  extra,
  children,
}: MasterDetailShellProps) {
  return (
    <Paper variant="outlined" sx={{ mt: 2, p: 2 }}>
      <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
        {title}
      </Typography>
      {summary && (
        <Stack direction="row" spacing={3} sx={{ mt: 0.5, color: 'text.secondary' }}>
          {summary}
        </Stack>
      )}
      {extra}
      <Divider sx={{ my: 2 }} />
      {children}
    </Paper>
  );
}
