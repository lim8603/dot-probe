import { useCallback, useEffect, useMemo, useState } from 'react';
import { Box, Button, Chip, Stack, Tab, Tabs, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate } from 'react-router-dom';
import PageGuide from '../../components/layout/PageGuide';
import { apiClient, buildPageQuery } from '../../api/client';
import { Dns, Layers, LocalOffer, Search, SystemUpdateAlt, type SvgIconComponent } from '../../components/icons';
import SwPackagesPanel from './SwPackagesPanel';
import SwReleasesPanel from './SwReleasesPanel';
import SwInstancesPanel from './SwInstancesPanel';
import SwUpdatesPanel from './SwUpdatesPanel';
import AgentDiscoveryPanel from './AgentDiscoveryPanel';
import { SW_TABS, type SoftwareLink, type SwScope, type SwTab } from './softwareScope';
import { fs } from '../../theme/tokens';

// Tab glyphs from icon-map: `layers`, `tag`, `server`, `search`, `update`.
const TAB_ICON: Record<SwTab, SvgIconComponent> = {
  packages: Layers,
  releases: LocalOffer,
  instances: Dns,
  discovery: Search,
  updates: SystemUpdateAlt,
};
/**
 * Paged resource behind each count badge. Discovery has none: it is a fresh scan, not stored
 * rows, so its tab carries no count.
 */
const TAB_RESOURCE: Partial<Record<SwTab, string>> = {
  packages: 'sw-packages',
  releases: 'sw-releases',
  instances: 'sw-instances',
  updates: 'sw-update-signals',
};

/** Total count per tab for the badges, ignoring the scope. Recounted on every tab switch, so adds and deletes show up. */
function useTabCounts(tab: SwTab) {
  const [counts, setCounts] = useState<Partial<Record<SwTab, number>>>({});
  useEffect(() => {
    let cancelled = false;
    for (const key of SW_TABS) {
      const resource = TAB_RESOURCE[key];
      if (!resource) continue;
      void apiClient
        .get<{ total: number }>(`/${resource}${buildPageQuery({ page: 0, pageSize: 1 })}`)
        .then((paged) => {
          if (!cancelled) setCounts((prev) => ({ ...prev, [key]: paged.total }));
        })
        .catch(() => {
          /* Badges are secondary; leave them empty on failure. */
        });
    }
    return () => {
      cancelled = true;
    };
  }, [tab]);
  return counts;
}

/**
 * Software screen: the three layers of ADR-046 as three tabs, package -> release -> installed
 * instance.
 *
 * They share one screen because they keep asking about each other: "releases of this package",
 * "hosts running this version", "package of this installation". Split into three screens, every
 * such question would mean rebuilding the scope by hand.
 *
 * Tab and scope are not in the URL. Master-detail selection across the app is component state
 * (`useMasterDetailSelection`); putting only the tab in the URL would mix two conventions on one
 * screen. If shareable links are needed, move all three together.
 */
export default function SoftwareView() {
  const { t } = useTranslation('solution');
  const navigate = useNavigate();
  const location = useLocation();
  // A link from another screen opens its tab; its filter and row apply to that first visit only, so
  // the person's own tab switch drops them.
  const link = location.state as SoftwareLink | null;
  const [entry, setEntry] = useState(link);
  const [tab, setTabState] = useState<SwTab>(link?.tab ?? 'packages');
  const setTab = useCallback((next: SwTab) => {
    setEntry(null);
    setTabState(next);
  }, []);
  // Consumed once, so a page reload does not repeat it.
  useEffect(() => {
    if (link) void navigate(location.pathname, { replace: true, state: null });
  }, [link, navigate, location.pathname]);
  const [scope, setScope] = useState<SwScope>({});
  const counts = useTabCounts(tab);

  // A drill-down sets the scope and the tab together. Setting them separately allows a switched
  // tab with an unfiltered list, which is what the scope chip row exists to prevent.
  const drill = useCallback((next: SwTab, patch: SwScope) => {
    setScope((prev) => ({ ...prev, ...patch }));
    setTab(next);
  }, [setTab]);

  const chips = useMemo(() => {
    const rows: { key: string; label: string; value: string; clear: () => void }[] = [];
    if (scope.packageId) {
      rows.push({
        key: 'package',
        label: t('software.package'),
        value: scope.packageName ?? scope.packageId,
        // Clearing the package also clears the release scope below it.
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
        label: t('software.release'),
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
      {/*
 * Header: title, help button and tabs (glyph and count badge) on one line. The page help
 * covers how the layers relate, remote operation rules and organization inheritance.
 */}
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
                    {/* Its place is held until the count arrives: a tab that moves under a press drops it. */}
                    {TAB_RESOURCE[key] && (
                      <Chip
                        aria-hidden
                        label={counts[key] ?? ''}
                        sx={{
                          height: 18,
                          minWidth: 34,
                          visibility: counts[key] === undefined ? 'hidden' : undefined,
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
        {tab === 'instances' && <SwInstancesPanel scope={scope} onDrill={drill} entry={entry} />}
        {tab === 'discovery' && (
          <AgentDiscoveryPanel
            head={
              <Typography variant="h6" noWrap>
                {t('software.tabs.discovery')}
              </Typography>
            }
            // An approved host is an install now; the installs tab reloads its list when it mounts.
            onApproved={() => setTab('instances')}
          />
        )}
        {tab === 'updates' && <SwUpdatesPanel />}
      </Box>
    </Box>
  );
}
