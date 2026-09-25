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
import { formatDateTime } from '../../lib/dateFormat';
import { useWorldPacks } from './useWorldPacks';
import { MONO_FONT } from '../../theme/theme';

type BackgroundMap = components['schemas']['Map'];
type Solution = components['schemas']['Solution'];

interface Props {
  map: BackgroundMap | null;
  /**
   * World pack hash of the viewing solution, highlighted in the list; `null` for a draft,
   * which has no promotion artifact yet (ADR-067).
   */
  pinnedHash: string | null;
  open: boolean;
  onClose: () => void;
}

/**
 * Version lineage panel for a background (ADR-020: immutable backgrounds, hash pins).
 *
 * Shows the timeline of the background's published world pack versions (immutable, hashed)
 * and the solutions pinning it. A pin that is not on the newest version gets an "update
 * available" chip; nothing propagates automatically, only an explicit repin in each
 * solution applies it.
 */
export default function VersionLineagePanel({ map, pinnedHash, open, onClose }: Props) {
  const { t } = useTranslation('solution');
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
            <Typography variant="body2" color="probe.textFaint" sx={{ py: 1 }}>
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
                        {formatDateTime(pack.created_at)}
                      </Typography>
                      <Chip
                        label={t('lineage.published')}
                        color="success"
                        variant="outlined"
                        icon={<LockOutlinedIcon sx={{ fontSize: 12 }} />}
                      />
                      {isPinned && <Chip label={t('lineage.pinnedHere')} color="primary" />}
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
                // A draft has no artifact yet (ADR-067), so one line saying it is created on promotion
                // replaces the hash.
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
                <Chip color="warning" variant="outlined" label={t('lineage.stale')} />
              )}
            </ListItem>
          ))}
          {pins.length === 0 && (
            <Typography variant="body2" color="probe.textFaint" sx={{ py: 1 }}>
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
