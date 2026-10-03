/**
 * Map object popup: zones, nodes, links, ports and equipment share **one card**. See ADR-068.
 *
 * It follows the robot popup so picking anything on the map follows one rule; a card per kind
 * would add a screen with every new kind. Only the kind and name in the header differ.
 *
 * The only control is the enabled switch. The live layout cannot be edited from monitoring
 * (ADR-020: live is immutable; to change it, copy and promote).
 */
import { Box, IconButton, Paper, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { Close as CloseIcon } from '../../components/icons';
import OverrideSwitch from './OverrideSwitch';
import type { OverrideKind, SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';

/** Kinds this popup handles; robots have their own popup. */
export type MapObjectKind = Exclude<OverrideKind, 'robot'>;

export interface MapObjectPopupProps {
  kind: MapObjectKind;
  objectId: string;
  /** Display name; objects without one (unnamed nodes) show the id instead. */
  name: string | null;
  /** One distinguishing fact per kind, such as a zone's category or a link's direction. */
  detail?: string | null;
  enabled: boolean;
  design: boolean;
  override?: SolutionOverride;
  canWrite: boolean;
  /** Why the switch cannot be used, when `canWrite` is false; see `OverrideSwitch`. */
  blockedReason?: string;
  busy?: boolean;
  onClose: () => void;
  onToggle: (enabled: boolean) => void;
  onSetReason: (reason: string) => void;
  onRevert: () => void;
}

export default function MapObjectPopup({
  kind,
  objectId,
  name,
  detail,
  enabled,
  design,
  override,
  canWrite,
  blockedReason,
  busy = false,
  onClose,
  onToggle,
  onSetReason,
  onRevert,
}: MapObjectPopupProps) {
  const { t } = useTranslation('fleet');

  return (
    <Paper
      elevation={8}
      data-object-popup={kind}
      sx={{ width: 240, borderRadius: 2, overflow: 'hidden', border: 1, borderColor: 'divider' }}
    >
      <Stack
        direction="row"
        alignItems="center"
        justifyContent="space-between"
        spacing={1}
        sx={{ px: 1.5, py: 1.25, bgcolor: 'grey.900', color: 'common.white' }}
      >
        <Stack sx={{ minWidth: 0 }}>
          {/* Kind first: the same id may be a zone or a node, and disabling the wrong kind of
              object is the costliest mistake on this screen. */}
          <Typography sx={{ fontSize: fs.badge, opacity: 0.8, lineHeight: 1.2 }}>
            {t(`override.kind.${kind}`)}
          </Typography>
          <Typography noWrap sx={{ fontSize: fs.body, fontWeight: 700 }}>
            {name ?? objectId}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="center" spacing={0.5}>
          {/* The header also shows a disabled state, so it is visible without reading the card. */}
          {!enabled && (
            <Box
              data-object-off
              sx={{
                px: 0.9,
                height: 20,
                display: 'flex',
                alignItems: 'center',
                borderRadius: 5,
                fontSize: fs.tag,
                fontWeight: 600,
                border: '1px dashed',
                borderColor: 'grey.500',
                color: 'grey.300',
              }}
            >
              {t('map.disabledTag')}
            </Box>
          )}
          <IconButton
            onClick={onClose}
            aria-label={t('popup.close')}
            sx={{ color: 'inherit', p: 0.25 }}
          >
            <CloseIcon sx={{ fontSize: 15 }} />
          </IconButton>
        </Stack>
      </Stack>

      <Stack spacing={1} sx={{ p: 1.5 }}>
        {detail && (
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{detail}</Typography>
        )}
        <OverrideSwitch
          enabled={enabled}
          design={design}
          override={override}
          canWrite={canWrite}
          blockedReason={blockedReason}
          busy={busy}
          onToggle={onToggle}
          onSetReason={onSetReason}
          onRevert={onRevert}
        />
      </Stack>
    </Paper>
  );
}
