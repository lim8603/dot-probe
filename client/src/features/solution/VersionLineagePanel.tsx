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
import { ContentCopy as ContentCopyIcon, Lock as LockOutlinedIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';
import { shortHash } from './solutionMeta';
import { useWorldPacks } from './useWorldPacks';
import { MONO_FONT } from '../../theme/theme';

type BackgroundMap = components['schemas']['Map'];
type Solution = components['schemas']['Solution'];

interface Props {
  map: BackgroundMap | null;
  /** 열람 주체 솔루션이 핀한 해시 — 목록에서 강조 표시. */
  /** 이 솔루션의 승격 산출물 해시 — 초안은 아직 없다(ADR-067). */
  pinnedHash: string | null;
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
export default function VersionLineagePanel({ map, pinnedHash, open, onClose }: Props) {
  const { t, i18n } = useTranslation('solution');
  const { packs, error: packsError } = useWorldPacks(open ? map?.id : null);
  const [pins, setPins] = useState<Solution[]>([]);
  const [pinsError, setPinsError] = useState<string | null>(null);
  const loadError = packsError ?? pinsError;

  useEffect(() => {
    if (!open || !map) return;
    let cancelled = false;
    void apiClient
      .get<Paged<Solution>>(
        `/solutions${buildPageQuery({
          page: 0,
          pageSize: 100,
          filters: { map_id: map.id },
        })}`,
      )
      .then((pinPage) => {
        if (!cancelled) setPins(pinPage.items);
      })
      .catch((error: unknown) => {
        if (!cancelled) setPinsError(error instanceof Error ? error.message : String(error));
      });
    return () => {
      cancelled = true;
    };
  }, [open, map]);

  const newestHash = packs[0]?.world_pack_hash;

  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth>
      <DialogTitle>
        {t('lineage.title')}
        <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
          {t('lineage.subtitle', { name: map?.name ?? '' })}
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
                    <Typography variant="body2" sx={{ fontFamily: MONO_FONT }} color="text.secondary">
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
                // 초안은 산출물이 아직 없다(ADR-067) — 해시 대신 「승격 시 생성」 한 줄.
                secondary={
                  sol.world_pack_hash
                    ? `@${shortHash(sol.world_pack_hash)}`
                    : t('detail.manifest.packPending')
                }
                slotProps={{
                  secondary: { sx: { fontFamily: sol.world_pack_hash ? MONO_FONT : undefined } },
                }}
              />
              {newestHash && sol.world_pack_hash && sol.world_pack_hash !== newestHash && (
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
