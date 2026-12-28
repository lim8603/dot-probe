import { useTranslation } from 'react-i18next';
import PickManyField, { type PickOption } from './PickManyField';

/** A payload type a slot may name. */
export type PayloadOption = PickOption;

/**
 * Picks the payload types a robot load slot takes. See ADR-086.
 *
 * Empty means the slot takes any payload, so the empty field says so instead of looking unset.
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
  readOnly?: boolean;
  onChange?: (next: string[]) => void;
}) {
  const { t } = useTranslation('solution');
  return (
    <PickManyField
      label={t('cellArray.payloads')}
      value={mixed ? [] : value}
      options={options}
      placeholder={t(mixed ? 'cellArray.multipleValues' : 'cellArray.anyPayload')}
      readOnly={readOnly}
      onChange={onChange}
    />
  );
}
