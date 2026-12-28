/**
 * Map object popup: zones, nodes, links, ports and equipment share **one card**. See ADR-068.
 *
 * It follows the robot popup so picking anything on the map follows one rule; a card per kind
 * would add a screen with every new kind. Only the kind and name in the header differ.
 *
 * The only control is the enabled switch, and on a door left open the person's confirmation that
 * it is closed (ADR-102). The live layout cannot be edited from monitoring (ADR-020: live is
 * immutable; to change it, copy and promote).
 */
import { useState } from 'react';
import { Box, Button, IconButton, Paper, Stack, Tooltip, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import { Close as CloseIcon, WarningAmber as WarningIcon } from '../../components/icons';
import DoorConfirmDialog, { type DoorLeftOpenFacts } from './DoorConfirmDialog';
import OverrideSwitch from './OverrideSwitch';
import type { OverrideKind, SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';
import { mapPopover, mapPopoverScroll } from '../layout/mapChrome';

/** Kinds this popup handles; robots have their own popup. */
export type MapObjectKind = Exclude<OverrideKind, 'robot'>;

/** A door's live facts for its popup (ADR-102); absent for any other object. */
export interface DoorCard {
  /** Display name of the door. */
  name: string;
  /** Who holds the door's zone, the robot in it first; empty = free. */
  holders: Array<{ kind: 'occupied' | 'reserved'; name: string }>;
  /** The left-open alarm standing against it, or `null`. */
  leftOpen: DoorLeftOpenFacts | null;
  /** Once this console confirmed it closed: who and when. */
  confirmed: { by: string; at: string } | null;
  /** Absent while it cannot be confirmed now: the button stays visible and says why. */
  onConfirm?: () => Promise<'confirmed' | 'notOpen'>;
  confirmBlocked?: string;
}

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
  /** A door's live facts; see {@link DoorCard}. */
  door?: DoorCard | null;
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
  door = null,
  onClose,
  onToggle,
  onSetReason,
  onRevert,
}: MapObjectPopupProps) {
  const { t } = useTranslation('fleet');

  return (
    <Paper elevation={0} data-object-popup={kind} sx={{ ...mapPopover, width: 240 }}>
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

      <Stack spacing={1} sx={{ ...mapPopoverScroll, p: 1.5 }}>
        {detail && (
          <Typography sx={{ fontSize: fs.caption, color: 'text.secondary' }}>{detail}</Typography>
        )}
        {door && <DoorSection door={door} />}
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
        {/*
         * A switched-off link turns robots already sent over it, except one on it or too near to stop;
         * without saying so the person who switched it off for a repair would not expect one to go by.
         */}
        {kind === 'link' && !enabled && (
          <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }} data-link-off-note>
            {t('override.linkNote')}
          </Typography>
        )}
      </Stack>
    </Paper>
  );
}

/** Chip shape shared by the door's holders and its grade, as the map draws its zone chips. */
const CHIP = {
  display: 'inline-flex',
  alignItems: 'center',
  height: 18,
  px: 0.75,
  borderRadius: 2,
  fontSize: fs.badge,
  fontWeight: 700,
  whiteSpace: 'nowrap',
} as const;

/**
 * A door's live section: who holds its zone, in the chips the map draws, and a door left open with
 * what the alarm says and the one way to clear it by hand. The alarm row in the alarm lane brings
 * the person here rather than carrying the control itself: one act, one place.
 */
function DoorSection({ door }: { door: DoorCard }) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const [confirming, setConfirming] = useState(false);
  const facts = door.leftOpen
    ? ([
        [t('door.robot'), door.leftOpen.robot],
        [t('door.task'), door.leftOpen.task],
        [t('door.stage'), door.leftOpen.stage],
        [t('door.raised'), door.leftOpen.elapsed],
      ] as const)
    : [];
  return (
    <Stack spacing={1} data-door-section>
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', flex: 'none' }}>
          {t('door.zone')}
        </Typography>
        <Stack
          direction="row"
          spacing={0.5}
          useFlexGap
          flexWrap="wrap"
          justifyContent="flex-end"
          sx={{ flex: 1, minWidth: 0 }}
        >
          {door.holders.length === 0 ? (
            <Typography sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary' }}>
              {t('door.free')}
            </Typography>
          ) : (
            door.holders.map((h) => (
              <Box
                key={`${h.kind}:${h.name}`}
                component="span"
                data-door-holder={h.kind}
                sx={
                  h.kind === 'occupied'
                    ? { ...CHIP, color: 'primary.contrastText', bgcolor: 'primary.main' }
                    : { ...CHIP, color: 'warning.dark', border: '1.5px dashed', borderColor: 'warning.main' }
                }
              >
                {t(h.kind === 'occupied' ? 'zoneState.occupied' : 'zoneState.reserved', { names: h.name })}
              </Box>
            ))
          )}
        </Stack>
      </Stack>
      {door.leftOpen && (
        <Stack
          spacing={0.75}
          data-door-left-open
          sx={{
            px: 1.1,
            py: 1,
            mx: -0.25,
            borderRadius: 1.5,
            border: 1,
            borderColor: 'warning.dark',
            bgcolor: alpha(theme.palette.warning.main, theme.palette.mode === 'dark' ? 0.12 : 0.07),
          }}
        >
          <Stack direction="row" alignItems="center" spacing={0.75}>
            <WarningIcon sx={{ fontSize: 15, color: 'warning.dark' }} />
            <Typography sx={{ fontSize: fs.caption, fontWeight: 700, color: 'warning.dark', flex: 1 }}>
              {t('door.leftOpen')}
            </Typography>
            <Box component="span" sx={{ ...CHIP, color: 'warning.contrastText', bgcolor: 'warning.main' }}>
              {t('door.warning')}
            </Box>
          </Stack>
          <Box sx={{ display: 'grid', gridTemplateColumns: 'auto 1fr', columnGap: 1.25, rowGap: 0.375 }}>
            {facts.map(([key, value]) => (
              <Box key={key} sx={{ display: 'contents' }}>
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{key}</Typography>
                <Typography
                  sx={{ fontSize: fs.caption, fontWeight: 600, textAlign: 'right', overflowWrap: 'anywhere' }}
                >
                  {value}
                </Typography>
              </Box>
            ))}
          </Box>
          <Tooltip title={door.onConfirm ? '' : (door.confirmBlocked ?? '')}>
            <span>
              <Button
                variant="outlined"
                color="inherit"
                size="small"
                disabled={!door.onConfirm}
                onClick={() => setConfirming(true)}
                data-door-confirm
                sx={{ fontSize: fs.help, whiteSpace: 'nowrap' }}
              >
                {t('door.confirm')}
              </Button>
            </span>
          </Tooltip>
        </Stack>
      )}
      {!door.leftOpen && door.confirmed && (
        <Typography data-door-confirmed sx={{ fontSize: fs.help, color: 'text.secondary' }}>
          {t('door.confirmed', door.confirmed)}
        </Typography>
      )}
      {confirming && door.leftOpen && door.onConfirm && (
        <DoorConfirmDialog
          door={door.name}
          facts={door.leftOpen}
          onConfirm={door.onConfirm}
          onClose={() => setConfirming(false)}
        />
      )}
    </Stack>
  );
}
