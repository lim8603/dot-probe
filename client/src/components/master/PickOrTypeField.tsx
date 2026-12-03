import { useState } from 'react';
import { MenuItem, Stack, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { CHOOSE_SELECT_SLOT_PROPS, chooseOption } from './chooseOption';

const CUSTOM = '__custom__';

/**
 * Select with one escape hatch, a final "Enter manually..." option that opens a text field.
 * The catalog supplies the list, and values outside it always turn up. Either way the stored
 * value is a single string.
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
}: {
  label: string;
  value: string;
  onChange: (next: string) => void;
  options: readonly string[];
  placeholder?: string;
  disabled?: boolean;
  testId?: string;
  /**
   * For a required field: the empty option reads as this faint "choose" line and cannot be picked
   * back, in place of the "none" option.
   */
  chooseText?: string;
}) {
  const { t } = useTranslation('common');
  const inList = value === '' || options.includes(value);
  // Show the text field when opened with an off-list value or after choosing manual entry.
  const [custom, setCustom] = useState(!inList);
  const showText = custom || !inList;

  return (
    <Stack spacing={1} sx={{ width: '100%' }}>
      <TextField
        select
        label={label}
        value={showText ? CUSTOM : value}
        disabled={disabled}
        fullWidth
        inputProps={{ 'data-testid': testId }}
        slotProps={chooseText ? CHOOSE_SELECT_SLOT_PROPS : undefined}
        onChange={(event) => {
          if (event.target.value === CUSTOM) {
            setCustom(true);
            onChange('');
            return;
          }
          setCustom(false);
          onChange(event.target.value);
        }}
      >
        {chooseText ? (
          chooseOption(chooseText)
        ) : (
          <MenuItem value="">
            <em>{t('pickOrType.none')}</em>
          </MenuItem>
        )}
        {options.map((option) => (
          <MenuItem key={option} value={option}>
            {option}
          </MenuItem>
        ))}
        <MenuItem value={CUSTOM}>{t('pickOrType.custom')}</MenuItem>
      </TextField>
      {showText && (
        <TextField
          label={t('pickOrType.customLabel', { label })}
          value={value}
          placeholder={placeholder}
          disabled={disabled}
          fullWidth
          autoFocus={custom}
          onChange={(event) => onChange(event.target.value)}
        />
      )}
    </Stack>
  );
}
