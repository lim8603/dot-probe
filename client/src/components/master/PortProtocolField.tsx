import { MenuItem, Stack, TextField, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from '@mui/material';
import { alpha } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import { type components } from '../../api/types';
import {
  type PortProtocol,
  MAX_PAUSE_LIMIT_S,
  MAX_PORT_RETRIES,
  pickProtocol,
  stageTimeouts,
  withExecutor,
  withPauseLimit,
  withRetries,
  withStageTimeouts,
} from './equipmentPortList';
import { type ProtocolMedium } from '../../features/master/useProtocols';
import { fs } from '../../theme/tokens';
import { systemName, systemStageName } from '../../lib/systemNames';
import { unitAdornment } from './withUnit';
import { moveFocusInList } from '../keyboard';

type Protocol = components['schemas']['Protocol'];

/**
 * Protocol of one port: pick a protocol and optionally override stage timeouts for this port.
 * The protocol body lives in master data; here it is only referenced, with medium, version
 * and stage count dimmed in each option.
 *
 * Each stage's timeout is edited in place: the placeholder is the protocol default, a typed
 * value highlights the row and marks it as set, and clearing the field reverts to the default.
 * See ADR-063.
 *
 * Who runs the handshake, how many times it may start over and how long one pause of the equipment
 * may hold a stage up belong to the port too: each depends on the equipment, not the protocol. An
 * empty pause limit leaves the robot's own. The fleet choice stays disabled, with its reason on the
 * button, because the fleet does not run a port's protocol yet and would carry none to the robot;
 * a port already saved with it still shows it and can be set back. See ADR-085.
 */
export default function PortProtocolField({
  value,
  protocols,
  onChange,
  disabled = false,
}: {
  value: PortProtocol | null | undefined;
  /** Standard templates plus the protocols of this instance's organization (`useProtocolCatalog`). */
  protocols: Protocol[];
  onChange: (next: PortProtocol | null) => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation('solution');
  const protocol = value ? protocols.find((p) => p.id === value.protocol_id) : undefined;
  const overrides = value?.timeout_overrides ?? {};
  const rows = stageTimeouts(protocol?.body.stages ?? [], overrides);
  const setCount = rows.filter((row) => row.current !== undefined).length;

  const pick = (protocolId: string) => onChange(pickProtocol(value, protocolId));

  const setStageTimeout = (index: number, raw: string) => {
    if (!value) return;
    const next: Record<string, number> = { ...overrides };
    const seconds = Number(raw);
    if (!raw.trim() || !Number.isFinite(seconds) || seconds < 1) delete next[String(index)];
    else next[String(index)] = Math.floor(seconds);
    onChange(withStageTimeouts(value, next));
  };

  const tail = (p: Protocol) =>
    t('port.protocolTail', { medium: t(`protocols.medium.${p.medium as ProtocolMedium}`), version: p.version, count: p.body.stages.length });

  return (
    <Stack spacing={0.75} sx={{ flex: 1, minWidth: 220 }} data-testid="port-protocol">
      <TextField
        select
        label={t('port.protocol')}
        value={value?.protocol_id ?? ''}
        disabled={disabled}
        onChange={(event) => pick(event.target.value)}
        // The closed select shows only the name; medium, version and stage count help while picking.
        slotProps={{
          htmlInput: { 'data-testid': 'port-protocol-select' },
          select: {
            renderValue: (selectedId: unknown) => {
              if (!selectedId) return t('port.protocolNone');
              const picked = protocols.find((p) => p.id === selectedId);
              return picked ? systemName(t, picked.name, picked.is_system) : String(selectedId).slice(0, 8);
            },
          },
        }}
      >
        <MenuItem value="">{t('port.protocolNone')}</MenuItem>
        {protocols.map((p) => (
          <MenuItem key={p.id} value={p.id}>
            <Stack direction="row" alignItems="baseline" spacing={1} sx={{ width: '100%', minWidth: 0 }}>
              <Typography variant="body2" noWrap sx={{ flex: 1 }}>
                {systemName(t, p.name, p.is_system)}
                {p.is_system ? ` · ${t('protocols.system.badge')}` : ''}
              </Typography>
              <Typography variant="caption" color="probe.textFaint" noWrap>
                {tail(p)}
              </Typography>
            </Stack>
          </MenuItem>
        ))}
        {/* Keep references outside the catalog (another organization, deleted) as an option so saving does not drop them. */}
        {value && !protocol && <MenuItem value={value.protocol_id}>{value.protocol_id.slice(0, 8)}</MenuItem>}
      </TextField>

      {value && (
        <Stack direction="row" alignItems="center" spacing={1}>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1, minWidth: 0 }}>
            {t('port.executor')}
          </Typography>
          <ToggleButtonGroup
            exclusive
            size="small"
            role="radiogroup"
            aria-label={t('port.executor')}
            value={value.executor ?? 'robot'}
            disabled={disabled}
            onChange={(_, next: PortProtocol['executor'] | null) => next && onChange(withExecutor(value, next))}
            onKeyDown={(event) => moveFocusInList(event, 'radio')?.click()}
            data-testid="port-executor"
          >
            <ToggleButton value="robot" role="radio" aria-checked={(value.executor ?? 'robot') === 'robot'} aria-pressed={undefined}>
              {t('port.executorRobot')}
            </ToggleButton>
            <Tooltip title={t('port.executorFleetLater')} describeChild>
              {/* A disabled button fires no pointer events, so the span carries the tooltip. */}
              <span>
                <ToggleButton
                  value="fleet"
                  role="radio"
                  aria-checked={value.executor === 'fleet'}
                  aria-pressed={undefined}
                  disabled
                >
                  {t('port.executorFleet')}
                </ToggleButton>
              </span>
            </Tooltip>
          </ToggleButtonGroup>
        </Stack>
      )}

      {value && (
        <Stack direction="row" alignItems="center" spacing={1}>
          {/* The help sits on the label, so typing in the field does not cover the rows below. */}
          <Tooltip title={t('port.retriesHelp')} placement="top-start">
            <Typography variant="caption" color="text.secondary" sx={{ flex: 1, minWidth: 0, cursor: 'help' }}>
              {t('port.retries')}
            </Typography>
          </Tooltip>
          <TextField
            type="number"
            placeholder="0"
            value={value.retries ?? ''}
            disabled={disabled}
            slotProps={{
              htmlInput: {
                min: 0,
                max: MAX_PORT_RETRIES,
                'aria-label': t('port.retries'),
                'data-testid': 'port-retries',
                style: { fontSize: fs.caption, padding: '3px 6px', textAlign: 'right' },
              },
            }}
            sx={{ width: 92, flex: 'none' }}
            onChange={(event) => onChange(withRetries(value, event.target.value))}
          />
        </Stack>
      )}

      {value && (
        <Stack direction="row" alignItems="center" spacing={1}>
          <Tooltip title={t('port.pauseLimitHelp')} placement="top-start">
            <Typography variant="caption" color="text.secondary" sx={{ flex: 1, minWidth: 0, cursor: 'help' }}>
              {t('port.pauseLimit')}
            </Typography>
          </Tooltip>
          <TextField
            type="number"
            placeholder={t('port.timeoutDefault')}
            value={value.pause_limit_s ?? ''}
            disabled={disabled}
            slotProps={{
              htmlInput: {
                min: 1,
                max: MAX_PAUSE_LIMIT_S,
                'aria-label': t('port.pauseLimit'),
                'data-testid': 'port-pause-limit',
                style: { fontSize: fs.caption, padding: '3px 6px', textAlign: 'right' },
              },
              input: { endAdornment: unitAdornment('s') },
            }}
            sx={{ width: 92, flex: 'none' }}
            onChange={(event) => onChange(withPauseLimit(value, event.target.value))}
          />
        </Stack>
      )}

      {value && rows.length > 0 && (
        <Stack spacing={0.25} data-testid="port-protocol-timeouts">
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
              {t('port.timeout')}
            </Typography>
            <Typography
              variant="caption"
              fontWeight={setCount > 0 ? 700 : 400}
              color={setCount > 0 ? 'warning.main' : 'probe.textFaint'}
            >
              {setCount > 0 ? t('port.timeoutSetCount', { count: setCount }) : t('port.timeoutDefault')}
            </Typography>
          </Stack>
          {rows.map((row) => {
            const set = row.current !== undefined;
            return (
              <Stack
                key={row.index}
                direction="row"
                alignItems="center"
                spacing={1}
                data-testid="port-protocol-timeout-row"
                sx={{
                  borderRadius: 1,
                  px: 0.5,
                  bgcolor: (theme) => (set ? alpha(theme.palette.warning.main, 0.1) : 'transparent'),
                }}
              >
                <Typography variant="body2" noWrap fontWeight={set ? 700 : 500} sx={{ flex: 1, minWidth: 0 }}>
                  {systemStageName(t, row.name, protocol?.is_system)}
                </Typography>
                <TextField
                  type="number"
                  placeholder={String(row.base)}
                  value={row.current ?? ''}
                  disabled={disabled}
                  slotProps={{
                    htmlInput: {
                      min: 1,
                      'aria-label': `${t('protocols.editor.timeout')} ${row.index}`,
                      style: { fontSize: fs.caption, padding: '3px 6px', textAlign: 'right' },
                    },
                    // Seconds unit cell, as on the protocol stage table.
                    input: { endAdornment: unitAdornment('s') },
                  }}
                  sx={{ width: 92, flex: 'none' }}
                  onChange={(event) => setStageTimeout(row.index, event.target.value)}
                />
                <Typography
                  variant="caption"
                  fontWeight={set ? 700 : 400}
                  color={set ? 'warning.main' : 'probe.textFaint'}
                  sx={{ width: 28, flex: 'none', textAlign: 'right' }}
                >
                  {set ? t('port.timeoutSet') : t('port.timeoutDefault')}
                </Typography>
              </Stack>
            );
          })}
        </Stack>
      )}
    </Stack>
  );
}
