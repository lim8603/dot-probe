import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { Autocomplete, Box, Button, Chip, Divider, IconButton, Stack, TextField, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { ApiError, type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { useAppDispatch } from '../../app/hooks';
import { normalizeChips } from '../../components/chips';
import SchemaFields from '../../components/CrudForm/SchemaFields';
import type { SpecFieldDef, SpecValues } from '../../components/CrudForm/schemaSpec';
import { SPEC_NUMBER_RE } from '../../components/CrudForm/schemaSpec';
import { Close } from '../../components/icons';
import { CardRow } from '../../components/master/CardRow';
import EditToggleBar from '../../components/master/EditToggleBar';
import EquipmentPortsField from '../../components/master/EquipmentPortsField';
import TypeSwapDialog, { type SwapOption } from '../../components/master/TypeSwapDialog';
import { parseCellArray } from '../../components/master/cellArray';
import { type EquipmentPort, portsOf } from '../../components/master/equipmentPortList';
import { notificationEnqueued } from '../ui/uiSlice';
import { asStringArray, useCapabilityOptions } from './capabilityList';
import { formatPortSummary } from './equipmentPorts';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizationLabel, useOrganizations } from './useOrganizations';
import { useProtocolCatalog } from './useProtocols';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { formatDate } from '../../lib/dateFormat';
import { systemName } from '../../lib/systemNames';
import { formatSpecValue, specLabel } from './equipmentSpec';

type Equipment = components['schemas']['Equipment'];
type EquipmentType = components['schemas']['EquipmentType'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

interface CardValues {
  name: string;
  organization_id: string;
  capabilities: string[];
  /** Values of the kind schema fields (number and select as strings, switch as boolean); empty means use the type's value. */
  specs: SpecValues;
  /** Only the keys outside the schema, as raw JSON (`{}` when none). */
  propertiesJson: string;
  ports: EquipmentPort[];
}

function propertiesOf(unit: Equipment): Record<string, unknown> {
  const props = unit.properties;
  return props && typeof props === 'object' && !Array.isArray(props) ? (props as Record<string, unknown>) : {};
}

/** One empty list for a kind without spec fields: a new one each render would undo the edit it renders. */
const NO_FIELDS: SpecFieldDef[] = [];

/** Instance properties override the type's spec: schema fields go to the form, only the other keys stay in the JSON field. */
function valuesOf(unit: Equipment, fields: SpecFieldDef[], typeSpec: Record<string, unknown>): CardValues {
  const props = propertiesOf(unit);
  const specs: SpecValues = {};
  const rest: Record<string, unknown> = { ...props };
  for (const f of fields) {
    const v = props[f.key];
    delete rest[f.key];
    // A switch has no empty state, so it shows the type's value when the instance has none (saved only when changed).
    if (f.kind === 'boolean') specs[f.key] = typeof v === 'boolean' ? v : typeSpec[f.key] === true;
    else specs[f.key] = v == null ? '' : String(v);
  }
  return {
    name: unit.name,
    organization_id: unit.organization_id ?? '',
    capabilities: asStringArray(unit.capabilities),
    specs,
    propertiesJson: JSON.stringify(rest, null, 2),
    ports: portsOf(unit.ports),
  };
}

/** Solution names from `Equipment.placements`, filled by the server view; an empty list when the shape does not match. */
function placementNames(unit: Equipment): string[] {
  if (!Array.isArray(unit.placements)) return [];
  return unit.placements.flatMap((p) =>
    typeof p === 'object' && p !== null && typeof (p as { solution_name?: unknown }).solution_name === 'string'
      ? [(p as { solution_name: string }).solution_name]
      : [],
  );
}

/**
 * Equipment properties card, the right column of the equipment page. It holds one picked
 * instance; the type's values are in the type header of the middle column.
 *
 * Opens read-only; the "Edit" text button beside the instance name unlocks it, and "Swap type" next
 * to it opens the shared swap dialog (ADR-069). The ports section uses the same port layout as the
 * type editor and the layout editor, and the number of ports is set by the type (ADR-066).
 */
export default function EquipmentUnitCard({
  unit,
  type,
  fields = NO_FIELDS,
  canWrite,
  onClose,
  onSaved,
  onSwapped,
}: {
  unit: Equipment;
  type: EquipmentType;
  /** Spec schema fields of the type's kind; instance properties are read and edited with the same fields and units. */
  fields?: SpecFieldDef[];
  canWrite: boolean;
  /** Closes the card (deselects the instance), in the column and in the drawer. */
  onClose: () => void;
  /** Server row after a save; the parent refreshes the card and the list with it. */
  onSaved: (unit: Equipment) => void;
  /** The type changed, so the instance left this list. */
  onSwapped: () => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const capabilityOptions = useCapabilityOptions('equipment');
  const geometry = useMemo(() => parseCellArray(type.ports), [type.ports]);
  const typeSpec = useMemo(() => propertiesOf({ properties: type.spec } as Equipment), [type.spec]);
  // Instance properties are overrides, so no field is required (empty means the type's value).
  const unitFields = useMemo(() => fields.map((f) => ({ ...f, required: false })), [fields]);
  const initial = useCallback(() => valuesOf(unit, unitFields, typeSpec), [unit, unitFields, typeSpec]);

  const [editing, setEditing] = useState(false);
  const [saving, setSaving] = useState(false);
  const form = useForm<CardValues>({ defaultValues: initial() });
  // Another row, or the same one saved, closes the edit. The kind's fields arriving after the card opened
  // only fill the form in, around what has been typed.
  const shown = useRef({ unit, typeSpec });
  useEffect(() => {
    const same = shown.current.unit === unit && shown.current.typeSpec === typeSpec;
    shown.current = { unit, typeSpec };
    form.reset(initial(), { keepDirtyValues: same });
    if (!same) setEditing(false);
  }, [initial, form, unit, typeSpec]);
  // Protocol choices for ports: standard templates plus protocols of the organization chosen in the form (the server rejects another organization's protocol with 422).
  const formOrganizationId = useWatch({ control: form.control, name: 'organization_id' });
  const protocolCatalog = useProtocolCatalog(formOrganizationId || null);

  const fail = (error: unknown) => {
    if (error instanceof ApiError && error.status === 412) {
      dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
      return;
    }
    const detail = error instanceof Error ? error.message : String(error);
    dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
  };

  const save = form.handleSubmit(async (values) => {
    let properties: Record<string, unknown> = {};
    if (values.propertiesJson.trim()) {
      try {
        const parsed: unknown = JSON.parse(values.propertiesJson);
        if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) throw new Error('not an object');
        properties = parsed as Record<string, unknown>;
      } catch {
        form.setError('propertiesJson', { message: t('equipments.validation.propertiesJson') });
        return;
      }
    }
    const original = propertiesOf(unit);
    for (const f of unitFields) {
      const v = values.specs[f.key];
      if (f.kind === 'boolean') {
        // Save a switch only when the instance already had a value or it differs from the type's, so an untouched switch does not become an override.
        if (typeof original[f.key] === 'boolean' || v !== (typeSpec[f.key] === true)) properties[f.key] = v === true;
        continue;
      }
      const text = typeof v === 'string' ? v.trim() : '';
      if (!text) continue;
      if (f.kind === 'number' && !SPEC_NUMBER_RE.test(text)) {
        form.setError(`specs.${f.key}`, { message: t('equipments.validation.specNumber') });
        return;
      }
      properties[f.key] = f.kind === 'number' ? Number(text) : text;
    }
    setSaving(true);
    try {
      // Optimistic locking: write with the ETag only when the server row still matches the row the card showed.
      const { data, etag } = await apiClient.getWithMeta<Equipment>(`/equipments/${unit.id}`);
      if (data.updated_at !== unit.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        onSaved(data);
        return;
      }
      const body: EveryField<UpsertEquipment> = {
        name: values.name.trim(),
        type_id: unit.type_id,
        properties,
        capabilities: normalizeChips(values.capabilities),
        organization_id: values.organization_id || null,
        ports: values.ports,
      };
      const updated = await apiClient.put<Equipment>(`/equipments/${unit.id}`, body, etag ? { ifMatch: etag } : undefined);
      dispatch(notificationEnqueued(tc('crud.updated'), 'success'));
      onSaved(updated);
    } catch (error) {
      fail(error);
    } finally {
      setSaving(false);
    }
  });

  // Swap type: candidates are the real models of the same kind (no generic type), read when the dialog opens.
  const [swapOpen, setSwapOpen] = useState(false);
  const [swapOptions, setSwapOptions] = useState<SwapOption[]>([]);
  const [swapBusy, setSwapBusy] = useState(false);
  const openSwap = async () => {
    setSwapOpen(true);
    setSwapOptions([]);
    try {
      const candidates = await fetchAllPages<EquipmentType>('/equipment-types', {
        sort: 'name:asc',
        filters: { kind: type.kind, is_system: false },
      });
      setSwapOptions(
        candidates
          .filter((candidate) => candidate.id !== type.id)
          .map((candidate) => ({
            id: candidate.id,
            name: candidate.name,
            meta: formatPortSummary(candidate.ports, t) ?? undefined,
          })),
      );
    } catch (error) {
      fail(error);
    }
  };
  const applySwap = async (typeId: string) => {
    setSwapBusy(true);
    try {
      const { data, etag } = await apiClient.getWithMeta<Equipment>(`/equipments/${unit.id}`);
      // Ports follow the new type's cells; the server carries over values with the same key (ADR-066).
      const body: EveryField<UpsertEquipment, 'ports'> = {
        name: data.name,
        type_id: typeId,
        properties: propertiesOf(data),
        capabilities: data.capabilities,
        organization_id: data.organization_id ?? null,
      };
      await apiClient.put<Equipment>(`/equipments/${unit.id}`, body, etag ? { ifMatch: etag } : undefined);
      const target = swapOptions.find((o) => o.id === typeId)?.name ?? typeId;
      dispatch(notificationEnqueued(t('equipments.instances.swap.done', { name: unit.name, type: target }), 'success'));
      setSwapOpen(false);
      onSwapped();
    } catch (error) {
      fail(error);
    } finally {
      setSwapBusy(false);
    }
  };

  const placements = placementNames(unit);
  const capabilities = asStringArray(unit.capabilities);
  const props = propertiesOf(unit);
  const fieldOf = (key: string) => unitFields.find((f) => f.key === key);
  const extraKeys = Object.keys(props).filter((key) => !fieldOf(key));
  return (
    <Stack sx={{ height: '100%', minHeight: 0 }} data-testid="equipment-unit-card">
      <Stack direction="row" alignItems="baseline" spacing={1} sx={{ px: 2, pt: 1.75, pb: 1.25, flex: 'none' }}>
        <Typography variant="h5" component="h2" sx={{ flex: 1 }}>
          {t('equipments.instances.card.title')}
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap sx={{ minWidth: 0 }}>
          {systemName(t, type.name, type.is_system)}
        </Typography>
        <Tooltip title={tc('action.close')}>
          <IconButton aria-label={tc('action.close')} onClick={onClose} sx={{ alignSelf: 'center', mr: -0.75 }}>
            <Close fontSize="small" />
          </IconButton>
        </Tooltip>
      </Stack>
      <Divider />
      {/* Instance header: name plus gray outlined text buttons. While editing, the name becomes an input. */}
      <Stack direction="row" alignItems="center" spacing={1} sx={{ px: 2, pt: 1.5, flex: 'none' }}>
        {editing ? (
          <Controller
            name="name"
            control={form.control}
            rules={{ validate: (v) => v.trim().length > 0 || t('equipments.validation.nameRequired') }}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
                slotProps={{ htmlInput: { 'aria-label': t('equipments.instances.form.name') } }}
              />
            )}
          />
        ) : (
          <Typography component="h3" variant="h6" noWrap sx={{ flex: 1, minWidth: 0 }}>
            {unit.name}
          </Typography>
        )}
        {canWrite && !editing && (
          <>
            <Button variant="outlined" color="inherit" onClick={() => void openSwap()}>
              {t('equipments.instances.swap.action')}
            </Button>
            <Button variant="outlined" color="inherit" onClick={() => setEditing(true)} data-testid="unit-card-edit">
              {t('equipments.instances.card.edit')}
            </Button>
          </>
        )}
      </Stack>

      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2, py: 1.5 }}>
        <Stack spacing={0.25}>
          <CardRow label={t('equipments.instances.columns.organization')}>
            {editing ? (
              <Controller
                name="organization_id"
                control={form.control}
                render={({ field }) => (
                  <OrganizationSelect
                    organizations={orgs.organizations}
                    value={field.value}
                    onChange={(value) => field.onChange(value ?? '')}
                    inRow
                  />
                )}
              />
            ) : (
              <Typography noWrap>{orgLabel(unit.organization_id)}</Typography>
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.capabilities')}>
            {editing ? (
              <Controller
                name="capabilities"
                control={form.control}
                render={({ field }) => (
                  <Autocomplete
                    multiple
                    freeSolo
                    fullWidth
                    options={capabilityOptions}
                    value={field.value}
                    onChange={(_, value) => field.onChange(normalizeChips(value))}
                    renderTags={(value, getTagProps) =>
                      value.map((option, index) => (
                        <Chip label={option} {...getTagProps({ index })} key={option} />
                      ))
                    }
                    renderInput={(params) => (
                      <TextField {...params} slotProps={{ htmlInput: { ...params.inputProps, 'aria-label': t('equipments.instances.columns.capabilities') } }} />
                    )}
                  />
                )}
              />
            ) : capabilities.length > 0 ? (
              <Stack direction="row" spacing={0.5} flexWrap="wrap" useFlexGap justifyContent="flex-end">
                {capabilities.map((cap) => (
                  <Chip key={cap} label={cap} variant="outlined" />
                ))}
              </Stack>
            ) : (
              <Typography color="probe.textFaint">—</Typography>
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.placement')}>
            {placements.length > 0 ? (
              <Typography noWrap title={placements.join(' · ')}>
                {placements.join(' · ')}
              </Typography>
            ) : (
              <Typography color="probe.warningText">{t('equipments.instances.unplaced')}</Typography>
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.registeredAt')}>
            <Typography color="text.secondary">{formatDate(unit.created_at)}</Typography>
          </CardRow>
          {editing ? (
            <>
              {/* Schema fields share the type spec's fields, units and options. Leaving one empty falls back to the type's value. */}
              <SchemaFields<CardValues>
                layout="row"
                fields={unitFields}
                control={form.control}
                namePrefix="specs"
                getLabel={(f) => specLabel(f, f.key, t)}
                getHelp={(f) => t(`equipments.propHelp.${f.key}`, { defaultValue: '' })}
                getOptionLabel={(f, option) => formatSpecValue(f, f.key, option, t)}
                emptyOption="—"
              />
              {/* Keys outside the schema as raw JSON, shown only when there are any. */}
              {extraKeys.length > 0 && (
                <CardRow label={t('equipments.instances.form.extraProperties')}>
                  <Controller
                    name="propertiesJson"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        fullWidth
                        multiline
                        minRows={2}
                        error={!!fieldState.error}
                        helperText={fieldState.error?.message}
                        slotProps={{
                          htmlInput: { 'aria-label': t('equipments.instances.form.extraProperties') },
                          input: { sx: { fontFamily: MONO_FONT, fontSize: fs.label } },
                        }}
                      />
                    )}
                  />
                </CardRow>
              )}
            </>
          ) : (
            // Read mode shows one row per key, with the same labels, units and option words as the type spec.
            Object.entries(props).map(([key, value]) => (
              <CardRow key={key} label={specLabel(fieldOf(key), key, t)}>
                <Typography noWrap>{formatSpecValue(fieldOf(key), key, value, t)}</Typography>
              </CardRow>
            ))
          )}
        </Stack>

        <Box sx={{ mt: 2 }}>
          <Controller
            name="ports"
            control={form.control}
            render={({ field }) => (
              <EquipmentPortsField
                value={field.value}
                onChange={field.onChange}
                editable={editing}
                protocols={protocolCatalog.protocols}
                geometry={geometry}
              />
            )}
          />
        </Box>
      </Box>

      {editing && (
        <EditToggleBar
          onCancel={() => {
            form.reset(initial());
            setEditing(false);
          }}
          onSave={() => void save()}
          saving={saving}
        />
      )}

      <TypeSwapDialog
        open={swapOpen}
        title={t('equipments.instances.swap.title')}
        subtitle={t('equipments.instances.swap.subtitle', { name: unit.name })}
        note={t('equipments.instances.swap.note')}
        emptyText={t('equipments.instances.swap.empty')}
        pickLabel={t('equipments.instances.swap.pick')}
        applyLabel={t('equipments.instances.swap.apply')}
        options={swapOptions}
        busy={swapBusy}
        onClose={() => setSwapOpen(false)}
        onApply={(id) => void applySwap(id)}
      />
    </Stack>
  );
}
