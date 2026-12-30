import { FormControlLabel, Radio, RadioGroup, Stack, Typography } from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';

import { fs } from '../../theme/tokens';

/**
 * A question with a few answers, one of which a person picks, each with what goes with it at the
 * row's end. `mark` is the data attribute that carries a row's value.
 */
export default function ChoiceCards<V extends string>({
  question,
  mark,
  value,
  onChange,
  options,
}: {
  question: string;
  mark: `data-${string}`;
  value: V | null;
  onChange: (value: V) => void;
  options: Array<{ value: V; label: string; note: string }>;
}) {
  const theme = useTheme();
  return (
    <>
      <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>{question}</Typography>
      <RadioGroup
        aria-label={question}
        value={value ?? ''}
        onChange={(e) => onChange(e.target.value as V)}
        sx={{ gap: 0.75 }}
      >
        {options.map((option) => {
          const chosen = value === option.value;
          return (
            <FormControlLabel
              key={option.value}
              value={option.value}
              {...{ [mark]: option.value }}
              control={<Radio size="small" />}
              label={
                <Stack direction="row" alignItems="center" spacing={1.25} sx={{ width: '100%' }}>
                  <Typography sx={{ flex: 'none', fontSize: fs.body, fontWeight: chosen ? 700 : 500 }}>
                    {option.label}
                  </Typography>
                  {/* It may name a place, whose id can be long. */}
                  <Typography
                    sx={{
                      flex: 1,
                      minWidth: 0,
                      textAlign: 'right',
                      fontSize: fs.help,
                      color: 'text.secondary',
                      overflowWrap: 'anywhere',
                    }}
                  >
                    {option.note}
                  </Typography>
                </Stack>
              }
              slotProps={{ typography: { component: 'div', sx: { flex: 1, minWidth: 0 } } }}
              sx={{
                m: 0,
                pr: 1.5,
                borderRadius: 1.5,
                border: '1px solid',
                borderColor: chosen ? 'primary.main' : 'divider',
                bgcolor: chosen ? alpha(theme.palette.primary.main, 0.08) : 'transparent',
              }}
            />
          );
        })}
      </RadioGroup>
    </>
  );
}
