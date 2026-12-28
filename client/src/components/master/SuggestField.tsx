import { useEffect, useState } from 'react';
import { Autocomplete, TextField } from '@mui/material';
import { apiClient } from '../../api/client';

/**
 * Text field that suggests values already in use and accepts new ones (freeSolo).
 *
 * Suggestions come from `GET /{resource}/field-values/{field}`, so the vocabulary is not
 * hard-coded: the first use of a site term becomes the next person's suggestion. When the
 * list fails to load the field stays usable with no suggestions.
 */
export default function SuggestField({
  resource,
  field,
  value,
  onChange,
  label,
  helperText,
  placeholder,
}: {
  /** API resource path segment: `payloads` or `robot-models`. */
  resource: string;
  /** Field name on the server's allow list. */
  field: string;
  value: string;
  onChange: (value: string) => void;
  label: string;
  helperText?: string;
  placeholder?: string;
}) {
  const [options, setOptions] = useState<string[]>([]);
  useEffect(() => {
    let cancelled = false;
    apiClient
      .get<string[]>(`/${resource}/field-values/${field}`)
      .then((values) => {
        if (!cancelled) setOptions(values);
      })
      .catch(() => {
        if (!cancelled) setOptions([]);
      });
    return () => {
      cancelled = true;
    };
  }, [resource, field]);

  return (
    <Autocomplete
      freeSolo
      options={options}
      value={value}
      inputValue={value}
      onInputChange={(_, next) => onChange(next)}
      onChange={(_, next) => onChange(typeof next === 'string' ? next : (next ?? ''))}
      renderInput={(params) => (
        <TextField {...params} label={label} helperText={helperText} placeholder={placeholder} />
      )}
    />
  );
}
