import type { ReactNode } from 'react';
import { Box, Button, Divider, Stack, Typography } from '@mui/material';
import { Edit as EditIcon } from '@mui/icons-material';
import { useTranslation } from 'react-i18next';

/** 상세 속성 한 칸 — 시안 `attrBox` 의 키/값 쌍. */
export interface DetailAttribute {
  label: string;
  /** 값이 없으면 `—` 로 자리를 지킨다 — 칸이 사라지면 다른 모델과 줄이 어긋난다. */
  value: ReactNode;
}

export interface MasterDetailShellProps {
  /** 선택 행의 표시 이름 — 셸 헤더. */
  title: string;
  /** 제목 옆 칩·배지 등(상태, 코드 등). */
  titleAdornment?: ReactNode;
  /** 제목 아래 한 줄 요약. */
  subtitle?: ReactNode;
  /** 헤더 우측 편집 액션 — 미지정 시 버튼을 숨긴다(RBAC 는 호출자가 판정). */
  onEdit?: () => void;
  /** 3열 속성 그리드 (시안 `attrBox`). */
  attributes?: DetailAttribute[];
  /** 속성 아래 자유 슬롯 (예: 능력 Chip 행). */
  extra?: ReactNode;
  /** 본문 — 인스턴스 하위 목록 패널 또는 대체 안내. */
  children: ReactNode;
}

/**
 * Pattern B 마스터-디테일 **상세 카드** (#104 공통화 → #110 시안 정합).
 *
 * 시안(`*MasterDetail`)의 우측 골격 그대로다: 헤더(이름 + 상태 + 편집) → 속성
 * 그리드 → 하위 목록. 속성을 문장으로 늘어놓지 않고 격자에 넣는 이유는, 같은
 * 자리에 같은 항목이 오면 모델을 바꿔 가며 볼 때 **값만 갈아 끼워** 읽히기
 * 때문이다. 문장형은 매번 처음부터 다시 읽어야 한다.
 */
export default function MasterDetailShell({
  title,
  titleAdornment,
  subtitle,
  onEdit,
  attributes,
  extra,
  children,
}: MasterDetailShellProps) {
  const { t } = useTranslation('common');
  return (
    <Stack sx={{ height: '100%', minHeight: 0 }}>
      <Stack
        direction="row"
        alignItems="flex-start"
        justifyContent="space-between"
        spacing={2}
        sx={{ px: 2.5, pt: 2.25, pb: 2, flex: 'none' }}
      >
        <Box sx={{ minWidth: 0 }}>
          <Stack direction="row" alignItems="center" spacing={1.25}>
            {/* 실제 제목 요소로 낸다(h2). 스타일만 준 <p> 는 크게 보일 뿐
                접근성 트리에서는 본문 문단이라, 화면 낭독기의 제목 이동에도
                제목으로 행을 찾는 코드에도 잡히지 않는다. */}
            <Typography component="h2" noWrap sx={{ fontSize: 19, fontWeight: 600 }}>
              {title}
            </Typography>
            {titleAdornment}
          </Stack>
          {subtitle && (
            <Typography sx={{ fontSize: 13, color: 'text.secondary', mt: 0.6 }}>
              {subtitle}
            </Typography>
          )}
        </Box>
        {onEdit && (
          <Button size="small" variant="outlined" startIcon={<EditIcon />} onClick={onEdit}>
            {t('action.edit')}
          </Button>
        )}
      </Stack>
      <Divider />
      {attributes && attributes.length > 0 && (
        <>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: { xs: 'repeat(2, 1fr)', sm: 'repeat(3, 1fr)' },
              gap: '16px 20px',
              px: 2.5,
              py: 2.25,
              bgcolor: 'action.hover',
              flex: 'none',
            }}
          >
            {attributes.map((attr) => (
              <Box key={attr.label} sx={{ minWidth: 0 }}>
                <Typography
                  sx={{
                    fontSize: 11.5,
                    fontWeight: 600,
                    color: 'text.disabled',
                    textTransform: 'uppercase',
                    letterSpacing: '.03em',
                    mb: 0.5,
                  }}
                >
                  {attr.label}
                </Typography>
                <Typography noWrap sx={{ fontSize: 14, fontWeight: 500 }}>
                  {attr.value || '—'}
                </Typography>
              </Box>
            ))}
          </Box>
          <Divider />
        </>
      )}
      {extra && <Box sx={{ px: 2.5, pt: 1.75, flex: 'none' }}>{extra}</Box>}
      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2.5, pt: 1.75, pb: 2.5 }}>
        {children}
      </Box>
    </Stack>
  );
}
