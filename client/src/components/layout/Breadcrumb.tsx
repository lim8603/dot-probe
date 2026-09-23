import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import { NAV_SECTIONS, type NavKey } from './navConfig';
import { fs } from '../../theme/tokens';

/**
 * 네비 낱말과 화면 이름이 다른 항목 — 마지막 칸은 `nav.page.<key>`.
 * 솔루션 섹션 넷 전부(#196 Master): 메뉴는 「관리 · 비교 · 승격 · 배포」, 화면 이름은 「솔루션 관리 · 솔루션 비교 · 솔루션 승격 · 솔루션 배포」.
 */
const PAGE_TITLED = ['solutions', 'compare', 'deploy'] as const;
type PageTitled = (typeof PAGE_TITLED)[number];
const hasPageTitle = (key: NavKey): key is PageTitled =>
  (PAGE_TITLED as readonly string[]).includes(key);

/**
 * 브레드크럼 (시안 `crumbParts`) — `<섹션> / <현재 화면>` 두 마디.
 *
 * 마지막 칸은 **화면 이름**이고 페이지 제목과 같다(#195 D7 — 한 규칙): 네비 낱말이 섹션 안의 짧은 말(관리 · 비교 · 승격 · 배포)인
 * 항목은 `nav.page.<key>`(솔루션 관리 · 솔루션 비교 · 솔루션 승격 · 솔루션 배포)를 쓴다. 화면 이름이
 * 섹션 낱말과 같으면 칸 하나만 둔다 — 첫 칸은 유지한다(#191 되물음 답).
 *
 * 경로 세그먼트를 그대로 늘어놓지 않는다: `/master/sw-packages` 는 운영자에게
 * "기준정보 / 소프트웨어"이지 "master / sw-packages" 가 아니다. 라벨의 단일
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

  const sectionLabel = match ? t(`nav.section.${match.section.key}`) : '';
  const pageLabel = match
    ? hasPageTitle(match.item.key)
      ? t(`nav.page.${match.item.key}`)
      : t(`nav.${match.item.key}`)
    : '';
  const parts = !match ? [] : pageLabel === sectionLabel ? [sectionLabel] : [sectionLabel, pageLabel];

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
            <Typography component="span" sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>
              /
            </Typography>
          )}
          <Typography
            component="span"
            sx={{
              fontSize: fs.body,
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
