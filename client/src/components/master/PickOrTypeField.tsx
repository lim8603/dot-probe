import PickField from './PickField';

/**
 * A value picked from a catalog list or typed when the list does not hold it, in one field: the
 * list is offered as one types, and whatever is typed is the value. The catalog supplies the list,
 * and values outside it always turn up. Either way the stored value is a single string; empty is
 * "none".
 */
export default function PickOrTypeField({
  label,
  value,
  onChange,
  options,
  placeholder,
  disabled,
  testId,
  chooseText,
  labelOf,
}: {
  label: string;
  value: string;
  onChange: (next: string) => void;
  options: readonly string[];
  placeholder?: string;
  disabled?: boolean;
  testId?: string;
  /** For a required field: the faint "choose" prompt the empty field shows. */
  chooseText?: string;
  /** The words a value reads as, listed or not; the value itself where none. */
  labelOf?: (value: string) => string;
}) {
  return (
    <PickField
      freeSolo
      value={value}
      onChange={onChange}
      options={options.map((option) => ({ id: option, label: labelOf?.(option) ?? option }))}
      unlistedLabel={labelOf}
      name={label}
      label={label}
      placeholder={chooseText ?? placeholder}
      disabled={disabled}
      testId={testId}
    />
  );
}
