import { useEffect, useState } from 'react';
import {
  Box,
  Chip,
  Dialog,
  DialogContent,
  DialogTitle,
  Divider,
  IconButton,
  List,
  ListItem,
  ListItemText,
  Stack,
  Tooltip,
  Typography,
} from '@mui/material';
import ContentCopyIcon from '@mui/icons-material/ContentCopy';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import { useTranslation } from 'react-i18next';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { shortHash } from './solutionMeta';

type Layout = components['schemas']['Layout'];
type WorldPackRow = components['schemas']['WorldPackRow'];
type Solution = components['schemas']['Solution'];

interface Props {
  layout: Layout | null;
  /** 열람 주체 솔루션이 핀한 해시 — 목록에서 강조 표시. */
  pinnedHash: string;
  open: boolean;
  onClose: () => void;
}

/**
 * 버전 계보 패널 — 배경 변형 (TASK-058E, J2 시안 / ADR-020 배경 불변+해시 핀).
 *
 * 배경(레이아웃)의 발행된 월드팩 버전 타임라인(불변·해시)과, 이 배경을 핀한
 * 솔루션 목록을 보여준다. 최신 버전이 아닌 핀에는 "업데이트 가능" 칩 — 자동
 * 전파는 없으며 각 솔루션의 "배경 업데이트"(명시적 재핀)로만 반영된다.
 * SW/작업지시서 변형의 계보(서명 검증·승인 이력)는 해당 도메인 구현 시 확장.
 */
export default function VersionLineagePanel({ layout, pinnedHash, open, onClose }: Props) {
  const { t, i18n } = useTranslation('solution');
  const [packs, setPacks] = useState<WorldPackRow[]>([]);
  const [pins, setPins] = useState<Solution[]>([]);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !layout) return;
    let cancelled = false;
    const query = buildPageQuery({
      page: 0,
      pageSize: 100,
      sort: 'created_at:desc',
      filters: {},
    });
    void Promise.all([
      apiClient.get<Paged<WorldPackRow>>(`/layouts/${layout.id}/world-packs${query}`),
      apiClient.get<Paged<Solution>>(
        `/solutions${buildPageQuery({
          page: 0,
          pageSize: 100,
          filters: { layout_id: layout.id },
        })}`,
      ),
    ])
      .then(([packPage, pinPage]) => {
        if (cancelled) return;
        setPacks(packPage.items);
        setPins(pinPage.items);
      })
      .catch((error: unknown) => {
        if (!cancelled) setLoadError(error instanceof Error ? error.message : String(error));
      });
    return () => {
      cancelled = true;
    };
  }, [open, layout]);

  const newestHash = packs[0]?.world_pack_hash;

  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle>
        {t('lineage.title')}
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
          {t('lineage.subtitle', { name: layout?.name ?? '' })}
        </Typography>
      </DialogTitle>
      <DialogContent dividers>
        {loadError && (
          <Typography variant="body2" color="error" sx={{ mb: 1 }}>
            {loadError}
          </Typography>
        )}
        <List dense disablePadding>
          {packs.length === 0 && !loadError && (
            <Typography variant="body2" color="text.disabled" sx={{ py: 1 }}>
              {t('lineage.empty')}
            </Typography>
          )}
          {packs.map((pack) => {
            const isPinned = pack.world_pack_hash === pinnedHash;
            return (
              <ListItem
                key={pack.world_pack_hash}
                disableGutters
                sx={{
                  borderLeft: 3,
                  borderColor: isPinned ? 'primary.main' : 'transparent',
                  pl: 1.5,
                  bgcolor: isPinned ? 'action.selected' : undefined,
                  borderRadius: 1,
                }}
                secondaryAction={
                  <Stack direction="row" spacing={0.5} alignItems="center">
                    <Typography variant="body2" sx={{ fontFamily: 'monospace' }} color="text.secondary">
                      @{shortHash(pack.world_pack_hash)}
                    </Typography>
                    <Tooltip title={t('lineage.copyHash')}>
                      <IconButton
                        size="small"
                        onClick={() => void navigator.clipboard.writeText(pack.world_pack_hash)}
                        aria-label={t('lineage.copyHash')}
                      >
                        <ContentCopyIcon sx={{ fontSize: 14 }} />
                      </IconButton>
                    </Tooltip>
                  </Stack>
                }
              >
                <ListItemText
                  primary={
                    <Stack direction="row" spacing={1} alignItems="center">
                      <Typography variant="body2" sx={{ fontWeight: 600 }}>
                        {new Date(pack.created_at).toLocaleString(i18n.language)}
                      </Typography>
                      <Chip
                        size="small"
                        label={t('lineage.published')}
                        color="success"
                        variant="outlined"
                        icon={<LockOutlinedIcon sx={{ fontSize: 12 }} />}
                      />
                      {isPinned && <Chip size="small" label={t('lineage.pinnedHere')} color="primary" />}
                    </Stack>
                  }
                />
              </ListItem>
            );
          })}
        </List>

        <Divider sx={{ my: 2 }} />
        <Typography variant="overline" color="text.secondary">
          {t('lineage.pinsTitle')}
        </Typography>
        <List dense disablePadding>
          {pins.map((sol) => (
            <ListItem key={sol.id} disableGutters>
              <ListItemText
                primary={sol.name}
                secondary={`@${shortHash(sol.world_pack_hash)}`}
                slotProps={{ secondary: { sx: { fontFamily: 'monospace' } } }}
              />
              {newestHash && sol.world_pack_hash !== newestHash && (
                <Chip size="small" color="warning" variant="outlined" label={t('lineage.stale')} />
              )}
            </ListItem>
          ))}
          {pins.length === 0 && (
            <Typography variant="body2" color="text.disabled" sx={{ py: 1 }}>
              {t('lineage.noPins')}
            </Typography>
          )}
        </List>
        <Box sx={{ mt: 1 }}>
          <Typography variant="caption" color="text.secondary">
            {t('lineage.noAutoPropagate')}
          </Typography>
        </Box>
      </DialogContent>
    </Dialog>
  );
}
