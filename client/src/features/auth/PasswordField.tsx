import { useState } from 'react';
import { Button, InputAdornment, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';

interface PasswordFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** What is wrong with it, under the field. */
  error?: string;
  /** `new-password` where one is made up, so the browser offers no saved one. */
  autoComplete?: 'current-password' | 'new-password';
}

/** Password field of the screens open before signing in, with its own show and hide. */
export default function PasswordField({ label, value, onChange, error, autoComplete }: PasswordFieldProps) {
  const { t } = useTranslation('auth');
  const [shown, setShown] = useState(false);
  return (
    <TextField
      fullWidth
      label={label}
      type={shown ? 'text' : 'password'}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      error={!!error}
      helperText={error}
      slotProps={{
        input: {
          autoComplete,
          endAdornment: (
            <InputAdornment position="end">
              <Button
                color="inherit"
                onClick={() => setShown((v) => !v)}
                sx={{ minWidth: 0, color: 'text.secondary' }}
              >
                {shown ? t('hidePassword') : t('showPassword')}
              </Button>
            </InputAdornment>
          ),
        },
      }}
    />
  );
}
