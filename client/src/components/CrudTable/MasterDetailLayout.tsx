import { createElement, type ReactNode } from 'react';
import { Box, Paper } from '@mui/material';
import { useLocation } from 'react-router-dom';
import { navIconFor } from '../layout/navConfig';

import EmptyState from '../EmptyState';

/** 시안 `cLeft` — 좌측 목록 고정 폭. */
const LIST_WIDTH = 452;
/** 셋째 칸 고정 폭 — 설비 속성 카드(디자인 4차 M7 답 · 가운데가 줄어든다). */
const ASIDE_WIDTH = 440;

export interface MasterDetailLayoutProps {
  /** 좌측 목록(레퍼런스 tier). */
  list: ReactNode;
  /** 우측 상세 — 선택이 없으면 `null` 을 주고 `placeholder` 가 대신 선다. */
  detail: ReactNode | null;
  placeholder: { title: string; description: string };
  /**
   * 셋째 칸(선택) — 상세 옆에 붙는 카드. 설비 페이지만 쓴다(Master #201 「설비만 세 칸」 —
   * 포트가 많은 개체의 속성은 넓은 칸이 든다). 상세 안에 넣으면 테두리가 두 겹이 된다(규칙 8).
   */
  aside?: ReactNode | null;
}

/**
 * Pattern B 2단 마스터-디테일 레이아웃 (ui_spec §3.1.1, 시안 `*MasterDetail`).
 *
 * 목록과 상세를 **나란히** 둔다. 상세를 목록 아래에 쌓으면 선택할 때마다 시선이
 * 세로로 크게 움직이고, 목록을 다시 보려면 스크롤을 되감아야 한다 — 레퍼런스를
 * 훑으며 인스턴스를 확인하는 것이 이 패턴의 용도인데 그 왕복이 매번 비용이 된다.
 *
 * 좁은 화면(<md)에서는 세로로 쌓는다: 452 + 430 px 이 들어가지 않으면 두 칸 다
 * 못 읽는 폭이 되기 때문이다.
 *
 * 선택이 없을 때 우측을 빈 채로 두지 않는다 — 빈 여백은 "고장"과 구분되지 않는다.
 */
export default function MasterDetailLayout({
  list,
  detail,
  placeholder,
  aside,
}: MasterDetailLayoutProps) {
  // 미선택 자리 = 그 화면의 메뉴 글리프(배럴의 정적 컴포넌트 — 렌더마다 새로 만드는 것이 아니다).
  const navIcon = navIconFor(useLocation().pathname);
  return (
    <Box
      sx={{
        display: 'flex',
        flexDirection: { xs: 'column', md: 'row' },
        gap: 2,
        alignItems: 'stretch',
        height: { md: '100%' },
        minHeight: 0,
      }}
    >
      <Paper
        variant="outlined"
        sx={{
          width: { xs: '100%', md: LIST_WIDTH },
          flex: { xs: '0 0 auto', md: '0 0 auto' },
          display: 'flex',
          flexDirection: 'column',
          minHeight: { xs: 0, md: 420 },
          overflow: 'hidden',
        }}
      >
        {list}
      </Paper>
      <Paper
        variant="outlined"
        sx={{
          flex: 1,
          // 셋째 칸이 서면 가운데가 줄어든다(디자인 4차 M7 답 — 목록 · 속성은 고정 폭).
          minWidth: { md: aside ? 280 : 430 },
          display: 'flex',
          flexDirection: 'column',
          minHeight: 420,
          overflow: 'hidden',
        }}
      >
        {detail ?? <EmptyState variant="select" title={placeholder.title} icon={navIcon && createElement(navIcon)} />}
      </Paper>
      {aside && (
        <Paper
          variant="outlined"
          data-testid="master-detail-aside"
          sx={{
            width: { xs: '100%', md: ASIDE_WIDTH },
            flex: '0 0 auto',
            display: 'flex',
            flexDirection: 'column',
            minHeight: 420,
            overflow: 'hidden',
          }}
        >
          {aside}
        </Paper>
      )}
    </Box>
  );
}
