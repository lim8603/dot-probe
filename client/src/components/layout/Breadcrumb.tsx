import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import { NAV_SECTIONS } from './navConfig';

/**
 * 브레드크럼 (시안 `crumbParts`) — `<섹션> / <현재 화면>` 두 마디.
 *
 * 경로 세그먼트를 그대로 늘어놓지 않는다: `/master/sw-packages` 는 운영자에게
 * "기준정보 / SW 패키지"이지 "master / sw-packages" 가 아니다. 라벨의 단일
 * 출처는 SideNav 와 같은 `NAV_SECTIONS` 이므로 메뉴 이름과 어긋날 수 없다.
 *
 * 하위 화면(예: 솔루션 상세)은 아직 자기 이름을 등록하지 않으므로 소속 항목까지만
 * 보여 준다 — 틀린 이름을 지어내는 것보다 낫다.
 */
export default function Breadcrumb() {
  const { t } = useTranslation();
  const { pathname } = useLocation();

  const match = NAV_SECTIONS.flatMap((section) =>
    section.items.map((item) => ({ section, item })),
  )
    .filter(({ item }) => pathname === item.path || pathname.startsWith(`${item.path}/`))
    .sort((a, b) => b.item.path.length - a.item.path.length)[0];

  const parts = match
    ? [t(`nav.section.${match.section.key}`), t(`nav.${match.item.key}`)]
    : pathname.startsWith('/settings')
      ? [t('nav.settings')]
      : [];

  return (
    <Box
      aria-label={t('nav.breadcrumb')}
      sx={{
        display: 'flex',
        alignItems: 'center',
        gap: 1,
        height: 44,
        px: 3.5,
        flex: 'none',
      }}
    >
      {parts.map((label, index) => (
        <Box key={label} sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          {index > 0 && (
            <Typography component="span" sx={{ fontSize: 13, color: 'text.disabled' }}>
              /
            </Typography>
          )}
          <Typography
            component="span"
            sx={{
              fontSize: 13,
              fontWeight: index === parts.length - 1 ? 600 : 400,
              color: index === parts.length - 1 ? 'text.primary' : 'text.secondary',
            }}
          >
            {label}
          </Typography>
        </Box>
      ))}
    </Box>
  );
}
