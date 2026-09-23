import type { ReactNode } from 'react';
import { Box, Button, Chip, Divider, Stack, Tab, Tabs, Typography } from '@mui/material';
import { Edit as EditIcon } from '../icons';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

/** 상세 속성 한 칸 — 시안 `attrBox` 의 키/값 쌍. */
/**
 * 격자 칸 · 머리 편집기 안의 입력 라벨은 **보이지 않게만** 숨긴다 — 칸 라벨이 이미 위에 서 있어 둘이면
 * 겹쳐 읽힌다(A8 라벨-위 뒤 #212). 접근성 이름은 남는다(낭독기 · `getByLabel`).
 */
const HIDE_FIELD_LABEL = {
  '& .MuiFormControl-root > .MuiInputLabel-root': {
    position: 'absolute',
    width: 1,
    height: 1,
    overflow: 'hidden',
    clip: 'rect(0 0 0 0)',
    whiteSpace: 'nowrap',
    m: 0,
  },
} as const;

export interface DetailAttribute {
  label: string;
  /** 값이 없으면 `—` 로 자리를 지킨다 — 칸이 사라지면 다른 모델과 줄이 어긋난다. */
  value: ReactNode;
  /**
   * 시안에는 있으나 **아직 서버 계약에 없는 자리** (#113, 이월 A8 — 릴리즈
   * 1.0.0 전까지의 방침). 라벨에 `*` 를 달고 값 자리에 사유를 적는다.
   *
   * 항목을 아예 빼면 다음 사람이 "이건 왜 없지"를 처음부터 다시 조사하고,
   * 빈칸만 두면 "값이 없음"인지 "못 읽음"인지 구분되지 않는다. `*` 는 격자를
   * 훑을 때의 시각적 축약일 뿐이라 **값에도 같은 뜻을 글로 적는다** — 낭독기는
   * 별표만으로 어느 항목이 미구현인지 알 수 없다.
   *
   * `value` 는 무시된다(계약에 없으니 넣을 값도 없다).
   */
  pending?: boolean;
  /**
   * 편집 중 이 칸에 세울 입력(TASK-177 S2 — 속성은 카드 안에서 고친다). 있으면 `value`
   * 대신 이 노드를 그린다 — 라벨 · 자리는 그대로라 읽기 ↔ 편집 사이에 격자가 움직이지 않는다.
   */
  editor?: ReactNode;
}

export interface MasterDetailShellProps {
  /** 선택 행의 표시 이름 — 셸 헤더. */
  title: string;
  /** 제목 옆 칩·배지 등(상태, 코드 등). */
  titleAdornment?: ReactNode;
  /** 제목 아래 한 줄 요약. */
  subtitle?: ReactNode;
  /**
   * 편집 중 제목 · 부제 자리에 세울 입력(이름 · 설명). 있으면 `title` · `subtitle` 대신
   * 그린다 — 헤더 우측(칩 · 버튼)은 그대로다.
   */
  headerEditor?: ReactNode;
  /** 헤더 우측 편집 액션 — 미지정 시 버튼을 숨긴다(RBAC 는 호출자가 판정). */
  onEdit?: () => void;
  /**
   * 상태 때문에 못 고칠 때의 사유(규칙 18 — 권한 없음은 숨기고, 상태는 보이되 비활성 +
   * 사유 툴팁). 있으면 `onEdit` 없이도 잠긴 「편집」 버튼이 선다(범용 설비 타입 등).
   */
  editLocked?: string;
  /**
   * 편집 버튼 **왼쪽**의 행 액션(시안 `detActions` — 비밀번호 변경 · 잠금 등).
   * 편집은 늘 맨 오른쪽이다 — 열 개 화면에서 같은 자리에 같은 버튼이 와야
   * 손이 외운다.
   */
  actions?: ReactNode;
  /** 머리 바로 아래 전폭 띠 — 지금 이 항목의 상태 사유(예: 비활성 조직 · 시안 `inactiveBar`). */
  notice?: ReactNode;
  /** 3열 속성 그리드 (시안 `attrBox`). */
  attributes?: DetailAttribute[];
  /**
   * 속성 칸의 최소 폭(px) — 주면 격자가 **카드 폭**에 맞춰 칸 수를 정한다(`auto-fit`).
   * 기본 3열은 뷰포트 기준이라, 세 칸 배치의 좁은 가운데(280)에서도 3열로 남는다(B62 · 시안 `EquipMasterDetail`).
   * 아무리 좁아도 **두 칸**은 지킨다 — 한 칸으로 쌓이면 속성이 아래 목록을 화면 밖으로 민다.
   */
  attributeMinWidth?: number;
  /** 속성 아래 자유 슬롯 (예: 능력 Chip 행). */
  extra?: ReactNode;
  /**
   * 헤더 아래 탭 행(시안 「구성 · 버전」 — TASK-177 S1). 어느 탭이 열렸든 헤더는 그대로고
   * 속성 격자 · 본문은 호출자가 탭에 맞춰 바꾼다. 미지정이면 탭 행이 없다.
   */
  tabs?: {
    value: string;
    onChange: (key: string) => void;
    items: { key: string; label: string; count?: number }[];
  };
  /**
   * 편집 중 — 제목 옆에 「편집 중」 칩이 서고 헤더의 편집 버튼은 숨는다(끝내는 길은
   * `footer` 의 저장 막대 · `EditToggleBar`). 편집 밖에서 카드는 읽기다.
   */
  editing?: boolean;
  /** 본문 — 인스턴스 하위 목록 패널 또는 대체 안내. */
  children: ReactNode;
  /** 본문 아래 고정 슬롯 — 스크롤 밖이라 늘 보인다(저장 막대 자리). */
  footer?: ReactNode;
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
  headerEditor,
  onEdit,
  editLocked,
  actions,
  notice,
  attributes,
  attributeMinWidth,
  extra,
  tabs,
  editing,
  children,
  footer,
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
        <Box sx={{ minWidth: 0, flex: headerEditor ? 1 : undefined }}>
          {/* 좁은 카드에서는 칩이 제목 아래 줄로 내려간다 — 제목이 칩과 폭을 다투지 않는다(B62). */}
          <Stack direction="row" alignItems="center" useFlexGap sx={{ flexWrap: 'wrap', columnGap: 1.25, rowGap: 0.5 }}>
            {headerEditor ? (
              <Box sx={{ flex: 1, minWidth: 0, ...HIDE_FIELD_LABEL }}>{headerEditor}</Box>
            ) : (
              // 실제 제목 요소로 낸다(h2). 스타일만 준 <p> 는 크게 보일 뿐
              // 접근성 트리에서는 본문 문단이라, 화면 낭독기의 제목 이동에도
              // 제목으로 행을 찾는 코드에도 잡히지 않는다.
              <Typography variant="h5" component="h2" noWrap sx={{ maxWidth: '100%' }}>
                {title}
              </Typography>
            )}
            {titleAdornment}
            {editing && (
              <Chip
                color="warning"
                variant="outlined"
                label={t('detail.editing')}
                data-testid="detail-editing"
                sx={{ height: 22, fontSize: fs.tag, fontWeight: 700 }}
              />
            )}
          </Stack>
          {subtitle && !headerEditor && (
            <Typography sx={{ fontSize: fs.body, color: 'text.secondary', mt: 0.6 }}>
              {subtitle}
            </Typography>
          )}
        </Box>
        {(actions || onEdit || editLocked) && !editing && (
          <Stack direction="row" spacing={1} alignItems="center" sx={{ flex: 'none' }}>
            {actions}
            {onEdit ? (
              <Button variant="outlined" color="inherit" startIcon={<EditIcon />} onClick={onEdit} data-testid="detail-edit">
                {t('action.edit')}
              </Button>
            ) : editLocked ? (
              // 비활성 버튼은 title 을 안 내므로 감싸는 span 이 사유를 든다.
              <Box component="span" title={editLocked} data-testid="detail-edit-locked">
                <Button variant="outlined" color="inherit" startIcon={<EditIcon />} disabled>
                  {t('action.edit')}
                </Button>
              </Box>
            ) : null}
          </Stack>
        )}
      </Stack>
      {tabs ? (
        // 탭 행이 헤더의 밑줄을 겸한다(시안 `tabRow` — border-bottom 하나).
        <Tabs
          value={tabs.value}
          onChange={(_, value: string) => tabs.onChange(value)}
          sx={{ px: 1.25, minHeight: 40, borderBottom: 1, borderColor: 'divider', flex: 'none' }}
        >
          {tabs.items.map((item) => (
            <Tab
              key={item.key}
              value={item.key}
              data-testid={`detail-tab-${item.key}`}
              sx={{ minHeight: 40, py: 0, fontSize: fs.label, fontWeight: 700, textTransform: 'none' }}
              label={
                <Stack direction="row" spacing={0.75} alignItems="center">
                  <span>{item.label}</span>
                  {item.count !== undefined && (
                    <Chip label={item.count} sx={{ height: 18, fontSize: fs.badge, fontWeight: 700 }} />
                  )}
                </Stack>
              }
            />
          ))}
        </Tabs>
      ) : (
        <Divider />
      )}
      {notice}
      {attributes && attributes.length > 0 && (
        <>
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: attributeMinWidth
                ? `repeat(auto-fit, minmax(min(${attributeMinWidth}px, calc(50% - 10px)), 1fr))`
                : { xs: 'repeat(2, 1fr)', sm: 'repeat(3, 1fr)' },
              gap: '16px 20px',
              px: 2.5,
              py: 2.25,
              bgcolor: 'probe.bgSubtle',
              flex: 'none',
            }}
          >
            {attributes.map((attr) => (
              <Box key={attr.label} sx={{ minWidth: 0 }} data-attr-pending={attr.pending || undefined}>
                <Typography
                  sx={{
                    fontSize: fs.tableHead,
                    fontWeight: 600,
                    color: 'text.disabled',
                    // 대문자 변환 없음 — 단위(「치수(mm)」)가 라벨에 들어간다(🧭 운반물 원장 #204 · 시안 `attrKey` 도 변환 없음).
                    letterSpacing: '.03em',
                    mb: 0.5,
                  }}
                >
                  {attr.label}
                  {attr.pending && (
                    // 장식이다 — 뜻은 아래 값과 범례가 진다. 접근성 이름에
                    // 섞이면 라벨로 항목을 찾는 코드가 전부 어긋난다(#111).
                    <Box component="span" aria-hidden sx={{ ml: 0.4, color: 'warning.main' }}>
                      *
                    </Box>
                  )}
                </Typography>
                {attr.editor ? (
                  <Box sx={HIDE_FIELD_LABEL}>{attr.editor}</Box>
                ) : (
                  <Typography
                    noWrap
                    sx={{
                      fontSize: fs.bodyStrong,
                      fontWeight: attr.pending ? 400 : 500,
                      color: attr.pending ? 'text.disabled' : undefined,
                      fontStyle: attr.pending ? 'italic' : undefined,
                    }}
                  >
                    {attr.pending ? t('pendingContract.value') : attr.value || '—'}
                  </Typography>
                )}
              </Box>
            ))}
          </Box>
          {attributes.some((attr) => attr.pending) && (
            // 범례는 한 번만. 별표를 처음 본 사람이 격자를 벗어나지 않고
            // 뜻을 알 수 있어야 한다.
            <Typography
              sx={{
                fontSize: fs.caption,
                color: 'text.disabled',
                px: 2.5,
                pb: 1.75,
                mt: -1,
                bgcolor: 'probe.bgSubtle',
              }}
            >
              {t('pendingContract.legend')}
            </Typography>
          )}
          <Divider />
        </>
      )}
      {extra && <Box sx={{ px: 2.5, pt: 1.75, flex: 'none' }}>{extra}</Box>}
      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2.5, pt: 1.75, pb: 2.5 }}>
        {children}
      </Box>
      {footer}
    </Stack>
  );
}
