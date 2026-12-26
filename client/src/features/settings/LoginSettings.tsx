import { Box, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import HintLabel from '../../components/master/HintLabel';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import { unitAdornment } from '../../components/master/withUnit';
import { LOGIN_FIELDS, loginProblem, loginRange, type SettingsDraft } from './settingsDraft';
import type { SettingRanges } from './useSettings';

/**
 * The sign-in category's two settings, side by side: when failed sign-ins lock an account, and how
 * long a person stays signed in. What each one does and its range show on hover over its name; the
 * range stands under the field only while what was typed is outside it.
 */
export default function LoginSettings({
  draft,
  base,
  ranges,
  onChange,
  readOnly,
}: {
  draft: SettingsDraft;
  base: SettingsDraft | null;
  ranges: SettingRanges;
  onChange: (patch: Partial<SettingsDraft>) => void;
  readOnly: boolean;
}) {
  const { t } = useTranslation('solution');
  return (
    <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(300px, 1fr))', gap: 3, alignItems: 'start' }}>
      {(['lock', 'session'] as const).map((group) => (
        <Stack key={group} spacing={1.5} data-settings-login={group}>
          <Typography variant="subtitle2" component="h2">
            {t(`settings.login.${group}`)}
          </Typography>
          <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 1.5 }}>
            {LOGIN_FIELDS.filter((f) => f.group === group).map((field) => {
              const label = t(`settings.login.${field.words}.label`);
              const unit = t(`settings.login.unit.${field.unit}`);
              const range = loginRange(field, ranges);
              const bad = loginProblem(field, draft, base, ranges);
              return (
                <TextField
                  key={field.key}
                  label={
                    <HintLabel
                      label={label}
                      hint={
                        <>
                          {t(`settings.login.${field.words}.hint`)}
                          {range && (
                            <>
                              <br />
                              {t('settings.login.range', { default: range.default, min: range.min, max: range.max, unit })}
                            </>
                          )}
                        </>
                      }
                    />
                  }
                  value={draft.login[field.key] ?? ''}
                  disabled={readOnly}
                  error={bad}
                  helperText={bad && range ? t('settings.login.invalid', { min: range.min, max: range.max }) : undefined}
                  onChange={(event) => onChange({ login: { ...draft.login, [field.key]: event.target.value } })}
                  slotProps={{
                    // The label holds a hover target, so it keeps its place above the field.
                    inputLabel: { shrink: true },
                    htmlInput: {
                      ...RIGHT_INPUT.htmlInput,
                      inputMode: 'numeric',
                      'aria-label': label,
                      'data-settings-login-field': field.words,
                    },
                    input: { endAdornment: unitAdornment(unit) },
                  }}
                />
              );
            })}
          </Box>
        </Stack>
      ))}
    </Box>
  );
}
