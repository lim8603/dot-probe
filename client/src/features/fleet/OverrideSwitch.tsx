/**
 * The enabled switch for a runtime override, one control for every map object popup and the
 * robot popup. See ADR-068.
 *
 * The screen uses a single word for it (the `override.use` label); the contract's `enabled` is a
 * separate name. Several screen names would make the same switch read as different things.
 *
 * **The switch acts immediately**, which is the reason this layer exists, so disabling is never
 * held back to collect a reason. The reason field opens **after** the toggle and only attaches a
 * reason to the same object.
 *
 * Temporariness is stated here, not by the map shape: revert-to-design and who / when live in this
 * control, while the map's grey dashed style is the same as a design-time disabled object.
 */
import { useState } from 'react';
import { Box, Button, Stack, Switch, TextField, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import type { SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';
import { formatDateTime } from '../../lib/dateFormat';

export interface OverrideSwitchProps {
  /** Effective value: the override if present, otherwise the design value. */
  enabled: boolean;
  /** Design value; the revert button names it as the state it returns to. */
  design: boolean;
  /** The object's override row; absent means it runs on the design value. */
  override?: SolutionOverride;
  /** Holds `fleet:override` (Manager and above). Otherwise the switch shows disabled with a reason. */
  canWrite: boolean;
  /**
   * Why the switch cannot be used; defaults to the Manager-and-above message.
   *
   * Taken as a prop because there are two causes needing different action: missing permission, and
   * nothing to name the override by (a robot connected without a serial number). See ADR-068.
   */
  blockedReason?: string;
  /** A write for this object is in flight; locks only this toggle. */
  busy?: boolean;
  onToggle: (enabled: boolean) => void;
  onSetReason: (reason: string) => void;
  /** Deletes the override, which is how the design value returns (there is no separate verb). */
  onRevert: () => void;
}

export default function OverrideSwitch({
  enabled,
  design,
  override,
  canWrite,
  blockedReason,
  busy = false,
  onToggle,
  onSetReason,
  onRevert,
}: OverrideSwitchProps) {
  const { t } = useTranslation('fleet');

  /**
   * The draft reason is held **together with the object it belongs to**.
   *
   * Syncing it in an effect would leave the previous object's reason in this field for one frame
   * after switching objects, and a save in that frame would attach it to the wrong object. Keying
   * the draft and resolving it during render leaves no such window.
   *
   * The key includes the server's reason, so once a save changes it the draft is dropped in favor
   * of the server value, which is authoritative.
   */
  const reasonKey = override
    ? `${override.kind}:${override.object_id}:${override.reason ?? ''}`
    : '';
  const [draft, setDraft] = useState<{ key: string; text: string }>({ key: '', text: '' });
  const reason = draft.key === reasonKey ? draft.text : (override?.reason ?? '');
  const setReason = (text: string) => setDraft({ key: reasonKey, text });

  const commitReason = () => {
    const next = reason.trim();
    if (next === (override?.reason ?? '')) return;
    onSetReason(next);
  };

  return (
    <Stack spacing={0.75}>
      <Stack direction="row" alignItems="center" spacing={0.5}>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', flex: 1 }}>
          {t('override.use')}
        </Typography>
        {/* The value is spelled out, not left to the switch position or color. */}
        <Typography sx={{ fontSize: fs.caption, fontWeight: 600 }}>
          {enabled ? t('override.on') : t('override.off')}
        </Typography>
        <Tooltip
          title={canWrite ? '' : (blockedReason ?? t('override.needManager'))}
          placement="top"
        >
          {/* Disabled elements fire no events, so the Tooltip needs a wrapping span. */}
          <Box component="span" sx={{ display: 'inline-flex' }}>
            <Switch
              checked={enabled}
              disabled={!canWrite || busy}
              onChange={(e) => onToggle(e.target.checked)}
              // MUI 7 `Switch` overwrites `inputProps` with its own `{ role: 'switch' }`, dropping the
              // label, so both go on the input slot.
              slotProps={{ input: { role: 'switch', 'aria-label': t('override.use') } }}
            />
          </Box>
        </Tooltip>
      </Stack>

      {/* Without permission the switch stays visible but disabled, and the reason is written out
          (a tooltip alone is read only on hover). */}
      {!canWrite && (
        <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }} data-override-blocked>
          {blockedReason ?? t('override.needManager')}
        </Typography>
      )}

      {/* A reason is asked only while an override exists; on an object running its design value
          the reason would have nothing to refer to. */}
      {override && canWrite && (
        <TextField
          fullWidth
          value={reason}
          placeholder={t('override.reasonPlaceholder')}
          onChange={(e) => setReason(e.target.value)}
          onBlur={commitReason}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              commitReason();
            }
          }}
          disabled={busy}
          inputProps={{ 'aria-label': t('override.reason'), maxLength: 200 }}
          sx={{ '& .MuiInputBase-input': { fontSize: fs.caption, py: 0.6 } }}
        />
      )}

      {/* Read-only users still see the reason: operators need to know what was disabled and why. */}
      {override?.reason && !canWrite && (
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{override.reason}</Typography>
      )}

      {/* Who and when: this is where the override reads as temporary. */}
      {override && (
        <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }} data-override-who>
          {t('override.setBy', {
            who: override.changed_by_name ?? t('override.unknownWho'),
            when: formatDateTime(override.changed_at),
          })}
        </Typography>
      )}

      {/* Revert is offered whenever an override exists. */}
      {override && canWrite && (
        <Button
          variant="text"
          onClick={onRevert}
          disabled={busy}
          data-override-revert
          sx={{ alignSelf: 'flex-start', fontSize: fs.help, px: 0.5, minWidth: 0 }}
        >
          {t(design ? 'override.revertToOn' : 'override.revertToOff')}
        </Button>
      )}
    </Stack>
  );
}
