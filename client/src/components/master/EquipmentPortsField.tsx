import { useState } from 'react';
import { Button, Chip, FormControlLabel, Stack, Switch, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { type components } from '../../api/types';
import { type CellArray, listGeometryOf } from './cellArray';
import { CardRow, CardValue } from './CardRow';
import { type EquipmentPort, directionOf, stageTimeoutText, stageTimeouts, summarizePorts } from './equipmentPortList';
import { PortDirectionField, PortOffsetField } from './portFields';
import PortLayout from './PortLayout';
import PortProtocolField from './PortProtocolField';
import { systemName, systemStageName } from '../../lib/systemNames';

type Protocol = components['schemas']['Protocol'];

/**
 * Port section of an equipment instance: edits the values of ports the instance owns.
 * The number and layout of ports come from the type; this section never adds or removes one.
 *
 * Renders through `PortLayout`: a grid for cell structures, otherwise rows whose tail shows
 * the protocol. The picked port's properties sit
 * directly below.
 *
 * The communication ID appears only when the protocol's medium is RF; for IR, facing each
 * other is the address. See ADR-066 and ADR-063.
 */
export default function EquipmentPortsField({
  value,
  onChange,
  editable,
  protocols,
  geometry,
}: {
  value: EquipmentPort[];
  onChange: (next: EquipmentPort[]) => void;
  editable: boolean;
  /** Standard templates plus the protocols of this instance's organization (`useProtocolCatalog`). */
  protocols: Protocol[];
  /** Port array of the instance's type, which carries cell positions. Falls back to rows in key order when keys do not match. */
  geometry?: CellArray;
}) {
  const { t } = useTranslation('solution');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  // The first picked port represents the selection; edits apply to every picked port.
  const selected = value.find((p) => p.id === selectedIds[0]) ?? null;
  const portOf = (id: string) => value.find((p) => p.id === id);
  /** Whether picked ports disagree on offset; if so the field shows "multiple values". */
  const offsetMixed =
    selectedIds.length > 1 &&
    new Set(selectedIds.map((id) => JSON.stringify(portOf(id)?.contact_offset ?? null))).size > 1;
  const layout =
    geometry && geometry.cells.length === value.length && geometry.cells.every((c) => portOf(c.id))
      ? geometry
      : listGeometryOf(value.map((p) => p.id));

  const patch = (next: Partial<EquipmentPort>) => {
    if (selectedIds.length === 0) return;
    onChange(value.map((p) => (selectedIds.includes(p.id) ? { ...p, ...next } : p)));
  };

  const protocolOf = (port: EquipmentPort) =>
    port.direct_comm ? protocols.find((p) => p.id === port.direct_comm?.protocol_id) : undefined;
  /** Names an attached protocol even when the catalog failed to load (short id instead of name). */
  const protocolName = (port: EquipmentPort) => {
    const protocol = protocolOf(port);
    if (protocol) return systemName(t, protocol.name, protocol.is_system);
    return port.direct_comm ? port.direct_comm.protocol_id.slice(0, 8) : null;
  };
  const usesCommId = (port: EquipmentPort) => protocolOf(port)?.medium === 'RF';

  return (
    <Stack spacing={1} data-testid="equipment-ports">
      <Stack direction="row" alignItems="baseline" spacing={1}>
        <Typography variant="subtitle2" sx={{ flex: 1 }}>
          {t('equipments.instances.ports.title')}
        </Typography>
        {value.length > 0 && (
          <Typography variant="caption" color="text.secondary">
            {summarizePorts(value, t)}
          </Typography>
        )}
      </Stack>

      {value.length === 0 ? (
        <Typography variant="body2" color="probe.textFaint">
          {t('equipments.instances.ports.none')}
        </Typography>
      ) : (
        <PortLayout
          geometry={layout}
          viewOf={(id) => {
            const port = portOf(id);
            return port
              ? { label: port.label, enabled: port.enabled !== false, direction: directionOf(port.direction), contact_offset: port.contact_offset }
              : undefined;
          }}
          selectedIds={selectedIds}
          onSelectionChange={setSelectedIds}
          showHelp={editable}
          tailOf={(id) => {
            const port = portOf(id);
            if (!port) return null;
            const name = protocolName(port);
            const commMissing = usesCommId(port) && !port.comm_id;
            return (
              <Typography
                variant="caption"
                noWrap
                color={commMissing ? 'warning.main' : name ? 'text.primary' : 'probe.textFaint'}
                fontWeight={commMissing ? 700 : 400}
              >
                {commMissing
                  ? `${name ?? ''} · ${t('equipments.instances.ports.commId')} ${t('equipments.instances.ports.commIdMissing')}`
                  : (name ?? t('port.protocolNone'))}
              </Typography>
            );
          }}
          testId="equipment-port-layout"
          rowTestId="equipment-port-row"
        />
      )}

      {value.length > 0 && (
        <Stack direction="row" alignItems="center" spacing={1}>
          <Typography variant="caption" color={selectedIds.length > 0 ? 'primary' : 'text.secondary'} sx={{ flex: 1 }}>
            {selectedIds.length > 0
              ? t('cellArray.selectedCount', { count: selectedIds.length })
              : t('cellArray.noneSelected')}
          </Typography>
          <Button
            variant="outlined"
            color="inherit"
            onClick={() => setSelectedIds(selectedIds.length === value.length ? [] : value.map((p) => p.id))}
          >
            {selectedIds.length === value.length ? t('cellArray.deselect') : t('cellArray.selectAll')}
          </Button>
        </Stack>
      )}

      {selected && !editable && (
        <Stack data-testid="equipment-port-selected">
          <CardRow label={<Chip color="primary" variant="outlined" label={t('equipments.instances.ports.title')} />}>
            <CardValue dim={false}>
              {selectedIds.length > 1 ? t('cellArray.selectedCount', { count: selectedIds.length }) : selected.id}
            </CardValue>
          </CardRow>
          {selectedIds.length === 1 && (
            <CardRow label={t('equipments.instances.ports.alias')}>
              <CardValue>{selected.label || '—'}</CardValue>
            </CardRow>
          )}
          <CardRow label={t('port.direction')}>
            <CardValue>{t(`port.directionOption.${directionOf(selected.direction)}`)}</CardValue>
          </CardRow>
          <CardRow label={t('port.protocol')}>
            <CardValue>{protocolName(selected) ?? t('port.protocolNone')}</CardValue>
          </CardRow>
          {/* What this port sets apart from its protocol; left out while nothing is set. */}
          {selected.direct_comm?.retries ? (
            <CardRow label={t('port.retries')}>
              <CardValue dim={false}>{t('port.retriesCount', { count: selected.direct_comm.retries })}</CardValue>
            </CardRow>
          ) : null}
          {selected.direct_comm?.pause_limit_s ? (
            <CardRow label={t('port.pauseLimit')}>
              <CardValue dim={false}>{`${selected.direct_comm.pause_limit_s} s`}</CardValue>
            </CardRow>
          ) : null}
          {stageTimeouts(protocolOf(selected)?.body, selected.direct_comm?.timeout_overrides)
            .filter((row) => row.current !== undefined)
            .map((row) => (
              <CardRow
                key={row.index}
                label={`${t('port.timeout')} · ${stageTimeoutText(row, (name) => systemStageName(t, name, protocolOf(selected)?.is_system)).names.join(' / ')}`}
              >
                <CardValue dim={false}>{`${row.current} s`}</CardValue>
              </CardRow>
            ))}
          {usesCommId(selected) && (
            <CardRow label={t('equipments.instances.ports.commId')}>
              <CardValue>{selected.comm_id || '—'}</CardValue>
            </CardRow>
          )}
          {(['x', 'y', 'z'] as const).map((axis) => (
            <CardRow key={axis} label={`${t('port.offset')} ${t(`port.offsetAxis.${axis}`)} · mm`}>
              <CardValue>{offsetMixed ? t('cellArray.multipleValues') : (selected.contact_offset?.[axis] ?? '—')}</CardValue>
            </CardRow>
          ))}
          <CardRow label={t('port.sensesPayload')}>
            <CardValue>{t(selected.senses_payload ? 'port.sensesPayloadOn' : 'port.sensesPayloadOff')}</CardValue>
          </CardRow>
          <CardRow label={t('equipments.instances.ports.use')}>
            <CardValue>{t(selected.enabled !== false ? 'port.useOn' : 'port.useOff')}</CardValue>
          </CardRow>
        </Stack>
      )}

      {selected && editable && (
        <Stack spacing={1} data-testid="equipment-port-selected">
          <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
            <Chip
              label={selectedIds.length > 1 ? t('cellArray.selectedCount', { count: selectedIds.length }) : selected.id}

            />
            {/* Labels are not bulk-editable, so the row hides while several ports are picked (as in CellArrayField). */}
            {selectedIds.length === 1 && (
              <TextField
                label={t('equipments.instances.ports.alias')}
                value={selected.label ?? ''}
                disabled={!editable}
                onChange={(e) => patch({ label: e.target.value || null })}
                sx={{ flex: 1, minWidth: 160 }}
              />
            )}
            <FormControlLabel
              sx={{ mr: 0 }}
              control={
                <Switch
                  checked={selected.enabled !== false}
                  disabled={!editable}
                  onChange={(e) => patch({ enabled: e.target.checked })}
                  slotProps={{ input: { role: 'switch', 'aria-label': t('equipments.instances.ports.use') } }}
                />
              }
              label={t('equipments.instances.ports.use')}
            />
          </Stack>

          <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
            <PortDirectionField
              value={directionOf(selected.direction)}
              onChange={(next) => patch({ direction: next })}
              disabled={!editable}
            />
            <PortOffsetField
              value={selected.contact_offset}
              mixed={offsetMixed}
              onChange={(next) => patch({ contact_offset: next })}
              disabled={!editable}
            />
            <FormControlLabel
              sx={{ mr: 0 }}
              control={
                <Switch
                  checked={selected.senses_payload === true}
                  disabled={!editable}
                  onChange={(e) => patch({ senses_payload: e.target.checked })}
                  slotProps={{ input: { role: 'switch', 'aria-label': t('port.sensesPayload') } }}
                />
              }
              label={t('port.sensesPayload')}
            />
          </Stack>

          {/* Protocol and communication ID go together: an address only means something for RF protocols. */}
          <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
            <PortProtocolField
              value={selected.direct_comm}
              protocols={protocols}
              disabled={!editable}
              onChange={(next) => patch({ direct_comm: next })}
            />
            {usesCommId(selected) && (
              <TextField
                label={t('equipments.instances.ports.commId')}
                value={selected.comm_id ?? ''}
                disabled={!editable}
                error={!selected.comm_id}
                helperText={selected.comm_id ? undefined : t('equipments.instances.ports.commIdMissing')}
                onChange={(e) => patch({ comm_id: e.target.value.trim() || null })}
                slotProps={{ htmlInput: { 'data-testid': 'port-comm-id' } }}
                sx={{ width: 150, flex: 'none' }}
              />
            )}
          </Stack>
        </Stack>
      )}
    </Stack>
  );
}
