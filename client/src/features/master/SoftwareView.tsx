import { useCallback, useEffect, useMemo, useState } from 'react';
import { Box, Button, Chip, Stack, Tab, Tabs, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import PageGuide from '../../components/layout/PageGuide';
import { apiClient, buildPageQuery } from '../../api/client';
import { Dns, Layers, LocalOffer, type SvgIconComponent } from '../../components/icons';
import SwPackagesPanel from './SwPackagesPanel';
import SwReleasesPanel from './SwReleasesPanel';
import SwInstancesPanel from './SwInstancesPanel';
import { SW_TABS, type SwScope, type SwTab } from './softwareScope';
import { fs } from '../../theme/tokens';

// 탭 글리프 = icon-map §10(`layers` · `tag` · `server`).
const TAB_ICON: Record<SwTab, SvgIconComponent> = { packages: Layers, releases: LocalOffer, instances: Dns };
const TAB_RESOURCE: Record<SwTab, string> = {
  packages: 'sw-packages',
  releases: 'sw-releases',
  instances: 'sw-instances',
};

/** 탭 건수 배지 — 좁힘과 무관한 전체 수. 패널에서 추가 · 삭제한 뒤 탭을 갈면 다시 센다. */
function useTabCounts(tab: SwTab) {
  const [counts, setCounts] = useState<Partial<Record<SwTab, number>>>({});
  useEffect(() => {
    let cancelled = false;
    for (const key of SW_TABS) {
      void apiClient
        .get<{ total: number }>(`/${TAB_RESOURCE[key]}${buildPageQuery({ page: 0, pageSize: 1 })}`)
        .then((paged) => {
          if (!cancelled) setCounts((prev) => ({ ...prev, [key]: paged.total }));
        })
        .catch(() => {
          /* 배지는 보조 정보다 — 실패하면 비워 둔다 */
        });
    }
    return () => {
      cancelled = true;
    };
  }, [tab]);
  return counts;
}

/**
 * 소프트웨어 화면 (TASK-160 슬라이스 2).
 *
 * ADR-046 의 3층이 그대로 탭 셋이다: **계열**(모델) → **릴리즈**(버전) →
 * **인스턴스**(설치본). 한 화면에 모으는 이유는 셋이 서로를 계속 되묻기
 * 때문이다 — *"이 계열의 릴리즈"* · *"이 버전이 도는 호스트"* · *"이 설치본의
 * 계열"*. 세 화면으로 갈라 두면 그 물음마다 좁힘을 손으로 다시 만들어야 한다.
 *
 * **탭과 좁힘은 URL 에 싣지 않는다.** 이 앱의 마스터-디테일 선택이 전부
 * 컴포넌트 상태이고(`useMasterDetailSelection`), 탭만 URL 에 두면 한 화면에
 * 두 관용구가 선다. 공유 링크가 필요해지면 그때 셋을 함께 옮긴다.
 */
export default function SoftwareView() {
  const { t } = useTranslation('solution');
  const [tab, setTab] = useState<SwTab>('packages');
  const [scope, setScope] = useState<SwScope>({});
  const counts = useTabCounts(tab);

  // 드릴다운은 **좁힘과 탭을 함께** 세운다. 둘을 따로 두면 탭만 바뀌고 목록은
  // 전체인 상태가 생기고, 그것이 시안이 칩 줄을 그린 이유다.
  const drill = useCallback((next: SwTab, patch: SwScope) => {
    setScope((prev) => ({ ...prev, ...patch }));
    setTab(next);
  }, []);

  const chips = useMemo(() => {
    const rows: { key: string; label: string; value: string; clear: () => void }[] = [];
    if (scope.packageId) {
      rows.push({
        key: 'package',
        label: t('software.scope.package'),
        value: scope.packageName ?? scope.packageId,
        // 계열을 풀면 그 아래 릴리즈 좁힘도 뜻을 잃는다 — 함께 푼다.
        clear: () =>
          setScope((prev) => ({
            ...prev,
            packageId: undefined,
            packageName: undefined,
            releaseId: undefined,
            releaseLabel: undefined,
          })),
      });
    }
    if (scope.releaseId) {
      rows.push({
        key: 'release',
        label: t('software.scope.release'),
        value: scope.releaseLabel ?? scope.releaseId,
        clear: () =>
          setScope((prev) => ({ ...prev, releaseId: undefined, releaseLabel: undefined })),
      });
    }
    return rows;
  }, [scope, t]);

  return (
    <Box
      sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box', display: 'flex', flexDirection: 'column' }}
    >
      {/* 머리 = 제목 + 「?」(답 1) + 탭(글리프 · 건수 배지) 한 줄 — 시안 `pageHead`.
          세 층의 관계 · 원격 조작 규칙 · 소유 조직 상속은 페이지 안내에 있다. */}
      <Stack
        direction="row"
        sx={{ alignItems: 'center', gap: 1, flexWrap: 'wrap', flex: 'none', mb: 1.5, borderBottom: 1, borderColor: 'divider' }}
      >
        <Typography variant="h5" component="h1">
          {t('software.title')}
        </Typography>
        <PageGuide page="software" />
        <Tabs
          value={tab}
          onChange={(_, next: SwTab) => setTab(next)}
          sx={{ ml: 2, minHeight: 44, '& .MuiTab-root': { minHeight: 44, fontSize: fs.bodyStrong } }}
        >
          {SW_TABS.map((key) => {
            const Icon = TAB_ICON[key];
            return (
              <Tab
                key={key}
                value={key}
                icon={<Icon sx={{ fontSize: 16 }} />}
                iconPosition="start"
                label={
                  <Stack direction="row" spacing={0.75} sx={{ alignItems: 'center' }}>
                    <span>{t(`software.tabs.${key}`)}</span>
                    {counts[key] !== undefined && (
                      <Chip
                        aria-hidden
                        label={counts[key]}
                        sx={{
                          height: 18,
                          fontSize: fs.tag,
                          fontWeight: 700,
                          ...(tab === key && { bgcolor: 'probe.bgSelected', color: 'primary.main' }),
                        }}
                      />
                    )}
                  </Stack>
                }
                sx={{ gap: 0.75 }}
              />
            );
          })}
        </Tabs>
      </Stack>

      {chips.length > 0 && (
        <Stack
          direction="row"
          sx={{ alignItems: 'center', gap: 1, flexWrap: 'wrap', flex: 'none', mb: 1 }}
        >
          <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.textFaint' }}>
            {t('software.scope.label')}
          </Typography>
          {chips.map((chip) => (
            <Chip
              key={chip.key}
              variant="outlined"
              label={`${chip.label} · ${chip.value}`}
              onDelete={chip.clear}
            />
          ))}
          <Button size="small" color="inherit" onClick={() => setScope({})} sx={{ color: 'text.secondary' }}>
            {t('software.scope.clearAll')}
          </Button>
        </Stack>
      )}

      <Box sx={{ flex: 1, minHeight: 0 }}>
        {tab === 'packages' && <SwPackagesPanel scope={scope} onDrill={drill} />}
        {tab === 'releases' && <SwReleasesPanel scope={scope} onDrill={drill} />}
        {tab === 'instances' && <SwInstancesPanel scope={scope} onDrill={drill} />}
      </Box>
    </Box>
  );
}
