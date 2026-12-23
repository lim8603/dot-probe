/**
 * "Disabled right now": a badge that opens a popover list of objects disabled by overrides.
 * See ADR-068.
 *
 * It is not a section of the operations panel because overrides must be read **paired with their
 * object on the map**, and another section in that panel would make "right now" read as history.
 *
 * With nothing disabled the badge stays, quietly stating that everything runs on design values;
 * that state is itself worth knowing.
 */
import { useState, useSyncExternalStore } from 'react';
import { createPortal } from 'react-dom';
import { Alert, Box, Divider, Paper, Popover, Stack, Typography, Button, Tooltip } from '@mui/material';
import { useTranslation } from 'react-i18next';

import EmptyState from '../../components/EmptyState';
import { WarningAmber as WarningIcon } from '../../components/icons';
import {
  deliveryReasonKey,
  type OverrideDelivery,
  type OverrideKind,
  type SolutionOverride,
} from './useSolutionOverrides';
import { fs } from '../../theme/tokens';
import { formatDateTime } from '../../lib/dateFormat';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';

export interface OffObjectsBadgeProps {
  /** Every override, including re-enabling ones; the list draws only the disabled ones. */
  rows: readonly SolutionOverride[];
  /** Manager and above; gates each row's revert button (every role can read). */
  canWrite: boolean;
  /**
   * Set while Fleet has not taken the solution's start (ADR-084): the revert buttons stay visible
   * but disabled, with this as the reason.
   */
  waitingReason?: string;
  /** Display name of an object, supplied by the owner of the map overlays. */
  nameOf: (kind: OverrideKind, objectId: string) => string | null;
  onRevert: (kind: OverrideKind, objectId: string) => void;
  /** Selects the object on the map when picked from the list, pairing the two. */
  onPick?: (kind: OverrideKind, objectId: string) => void;
  /**
   * Whether Fleet has these overrides. While it is behind, the list is what was saved, not what
   * robots run on, and the badge says so.
   */
  delivery?: OverrideDelivery | null;
  /**
   * The latest delivery read failed. The badge then warns that delivery cannot be confirmed
   * instead of repeating the last answer, which may no longer hold.
   */
  deliveryUnknown?: boolean;
  /** Why that read failed, said under the warning. */
  deliveryError?: string | null;
}

const SLOT_SELECTOR = '[data-rewind-off-slot]';
const findSlot = () => document.querySelector<HTMLElement>(SLOT_SELECTOR);
/** Detects the rewind bar mounting late through DOM mutations, so render never sets state. */
function subscribeToDom(onChange: () => void) {
  const observer = new MutationObserver(onChange);
  observer.observe(document.body, { childList: true, subtree: true });
  return () => observer.disconnect();
}

/** Badge and popover listing the objects disabled by runtime overrides. */
export default function OffObjectsBadge({
  rows,
  canWrite,
  waitingReason,
  nameOf,
  onRevert,
  onPick,
  delivery = null,
  deliveryUnknown = false,
  deliveryError = null,
}: OffObjectsBadgeProps) {
  const { t } = useTranslation('fleet');
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  // The badge sits beside the live badge in the rewind bar (`data-rewind-off-slot` in `RewindBar`).
  // The bar mounts only after the first live frame, so the slot is found by watching the DOM.
  // Without the bar the badge stays at the map's lower left; either way it is one `data-off-badge`.
  const slot = useSyncExternalStore(subscribeToDom, findSlot, () => null);

  // Count only disabled objects: overrides also re-enable objects disabled in the design, and those
  // rows are in `rows` too.
  const off = rows.filter((r) => !r.enabled);
  const behindKey = deliveryReasonKey(delivery, deliveryUnknown);

  const pill = (
    <Paper
      elevation={3}
      data-off-badge={off.length}
      data-off-behind={behindKey ? '' : undefined}
      data-off-delivery-unknown={deliveryUnknown ? '' : undefined}
      onClick={(e) => setAnchor(e.currentTarget)}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          setAnchor(e.currentTarget);
        }
      }}
      sx={{
        ...(slot
          ? { boxShadow: 'none' }
          : {
              // Fallback position without the bar: above the minimap in the lower left.
              position: 'absolute',
              left: 12,
              bottom: 250,
              zIndex: 3,
            }),
        height: 25,
        px: '10px',
        flex: 'none',
        whiteSpace: 'nowrap',
        cursor: 'pointer',
        display: 'flex',
        alignItems: 'center',
        borderRadius: '13px',
        fontSize: fs.label,
        fontWeight: 700,
        fontVariantNumeric: 'tabular-nums',
        bgcolor: 'transparent',
        gap: 0.5,
        // Solid warning outline when something is disabled (the label carries the meaning, color
        // assists); a quiet grey dashed outline at 0, the usual state. Fleet being behind outranks
        // both, since the list then is not what robots run on.
        ...(behindKey
          ? { color: 'probe.errorText', border: '1px solid', borderColor: 'error.main' }
          : off.length > 0
            ? { color: 'probe.warningText', border: '1px solid', borderColor: 'warning.main' }
            : { color: 'text.secondary', border: '1px dashed', borderColor: 'text.disabled' }),
      }}
    >
      {behindKey && <WarningIcon sx={{ fontSize: 14 }} />}
      <span>
        {off.length > 0
          ? t('override.offPillCount', { count: off.length })
          : t('override.offListEmpty')}
        {behindKey &&
          ` · ${t(deliveryUnknown ? 'override.delivery.unknownPill' : 'override.delivery.pill')}`}
      </span>
    </Paper>
  );

  return (
    <>
      {slot ? createPortal(pill, slot) : pill}

      <Popover
        open={anchor !== null}
        anchorEl={anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: 'top', horizontal: 'left' }}
        transformOrigin={{ vertical: 'bottom', horizontal: 'left' }}
        slotProps={{ paper: { sx: { width: 320, maxHeight: 360 } } }}
      >
        <Typography
          variant="caption"
          sx={{ px: 1.5, pt: 1.25, pb: 0.5, display: 'block', fontWeight: 700 }}
        >
          {t('override.offListTitle')}
        </Typography>
        {behindKey && (
          <Alert
            severity="error"
            icon={<WarningIcon fontSize="inherit" />}
            data-off-delivery
            sx={{ mx: 1, mb: 1, py: 0.25, fontSize: fs.help }}
          >
            <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>
              {t(deliveryUnknown ? 'override.delivery.unknownTitle' : 'override.delivery.title')}
            </Typography>
            <Typography sx={{ fontSize: fs.help }}>
              {deliveryUnknown
                ? t(behindKey)
                : `${t(behindKey)} ${t('override.delivery.retrying')}`}
            </Typography>
            {deliveryUnknown && deliveryError && (
              <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{deliveryError}</Typography>
            )}
            {!deliveryUnknown && delivery?.attempted_at && (
              <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                {t('override.delivery.lastAttempt', {
                  when: formatDateTime(delivery.attempted_at),
                })}
              </Typography>
            )}
          </Alert>
        )}
        <Divider />
        {off.length === 0 ? (
          <Box sx={{ p: 1.5 }}>
            <EmptyState variant="dense" title={t('override.offListEmpty')} />
          </Box>
        ) : (
          <Stack role="list" divider={<Divider />}>
            {off.map((row) => (
              <Stack
                key={`${row.kind}:${row.object_id}`}
                role="listitem"
                spacing={0.25}
                sx={{ px: 1.5, py: 1 }}
              >
                <Stack direction="row" alignItems="center" spacing={0.75}>
                  <Box
                    component="span"
                    sx={{
                      px: 0.625,
                      height: 17,
                      lineHeight: '17px',
                      borderRadius: 0.75,
                      fontSize: fs.micro,
                      fontWeight: 700,
                      bgcolor: 'action.selected',
                      color: 'text.secondary',
                      flex: 'none',
                    }}
                  >
                    {t(`override.kind.${row.kind}`, { defaultValue: row.kind })}
                  </Box>
                  <Typography
                    noWrap
                    sx={{
                      fontSize: fs.label,
                      fontWeight: 600,
                      flex: 1,
                      ...FOCUS_RING,
                      ...(onPick ? { cursor: 'pointer', textDecoration: 'underline' } : null),
                    }}
                    {...buttonProps(
                      onPick
                        ? () => {
                            onPick(row.kind as OverrideKind, row.object_id);
                            setAnchor(null);
                          }
                        : undefined,
                    )}
                  >
                    {nameOf(row.kind as OverrideKind, row.object_id) ?? row.object_id}
                  </Typography>
                  {canWrite && (
                    <Tooltip title={waitingReason ?? ''} placement="top">
                      {/* Disabled elements fire no events, so the Tooltip needs a wrapping span. */}
                      <Box component="span" sx={{ display: 'inline-flex', flex: 'none' }}>
                        <Button
                          variant="text"
                          disabled={Boolean(waitingReason)}
                          onClick={() => onRevert(row.kind as OverrideKind, row.object_id)}
                          sx={{ fontSize: fs.help, px: 0.5, minWidth: 0 }}
                        >
                          {t('override.revert')}
                        </Button>
                      </Box>
                    </Tooltip>
                  )}
                </Stack>
                {row.reason && (
                  <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                    {row.reason}
                  </Typography>
                )}
                {/* Who and when: this is what marks the override as temporary. */}
                <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                  {t('override.setBy', {
                    who: row.changed_by_name ?? t('override.unknownWho'),
                    when: formatDateTime(row.changed_at),
                  })}
                </Typography>
              </Stack>
            ))}
          </Stack>
        )}
      </Popover>
    </>
  );
}
