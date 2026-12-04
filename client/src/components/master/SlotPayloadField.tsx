import { Autocomplete, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';

/** A payload type a slot may name. */
export interface PayloadOption {
  id: string;
  name: string;
}

/**
 * Picks the payload types a robot load slot takes. See ADR-086.
 *
 * Empty means the slot takes any payload, so the empty field says so instead of looking unset.
 * An id missing from `options` (a payload deleted since) stays as a short id until removed:
 * dropping it silently would widen what the slot takes on the next save.
 */
export default function SlotPayloadField({
  value,
  options,
  mixed = false,
  readOnly = false,
  onChange,
}: {
  value: string[];
  options: readonly PayloadOption[];
  /** Picked slots disagree; the field shows "multiple values" and a pick replaces them all. */
  mixed?: boolean;
  /** Shows the chips without remove or open controls, at full contrast so they read as facts. */
  readOnly?: boolean;
  onChange?: (next: string[]) => void;
}) {
  const { t } = useTranslation('solution');
  const byId = new Map(options.map((o) => [o.id, o]));
  const shown = mixed ? [] : value.map((id) => byId.get(id) ?? { id, name: id.slice(0, 8) });
  return (
    <Autocomplete
      multiple
      size="small"
      options={options}
      value={shown}
      getOptionLabel={(o) => o.name}
      isOptionEqualToValue={(a, b) => a.id === b.id}
      filterSelectedOptions
      readOnly={readOnly}
      forcePopupIcon={readOnly ? false : 'auto'}
      onChange={(_, next) => onChange?.([...new Set(next.map((o) => o.id))])}
      sx={{ minWidth: 260, flex: 1 }}
      renderInput={(params) => (
        <TextField
          {...params}
          label={t('cellArray.payloads')}
          placeholder={
            shown.length > 0 ? undefined : mixed ? t('cellArray.multipleValues') : t('cellArray.anyPayload')
          }
        />
      )}
    />
  );
}
