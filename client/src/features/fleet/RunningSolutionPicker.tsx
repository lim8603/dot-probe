import { useId } from 'react';
import { Autocomplete, Box, TextField, Typography } from '@mui/material';
import LifecycleChip from '../solution/LifecycleChip';
import { fs } from '../../theme/tokens';

/** A running solution as the picker lists it. */
export interface PickableSolution {
  id: string;
  name: string;
  lifecycle: string;
}

export interface RunningSolutionPickerProps<T extends PickableSolution> {
  options: readonly T[];
  value: T | null;
  onChange: (picked: T | null) => void;
  /** Bar label beside the field, for the eye; the field's accessible name is `pickLabel`. */
  barLabel: string;
  pickLabel: string;
  placeholder: string;
  noResults: string;
  /** Group headings; without them the list is not grouped. */
  groups?: { live: string; simulation: string };
  /** A count drawn on an option (active alarms, say); null or 0 draws nothing. */
  badgeOf?: (id: string) => number | null;
  badgeLabel?: (n: number) => string;
  /** Controlled open state, for a control elsewhere that opens the list. */
  open?: boolean;
  onOpen?: () => void;
  onClose?: () => void;
}

/**
 * The running-solution selector of the screens that watch one running solution at a time.
 *
 * Every row and the closed field carry the same lifecycle pill as the solution list, so a console
 * attached to a simulation says so at a glance; the closed field also reads the lifecycle out to
 * assistive technology. Fixed width: with only a minimum, the chosen name's length would make the
 * bar jump.
 */
export default function RunningSolutionPicker<T extends PickableSolution>({
  options,
  value,
  onChange,
  barLabel,
  pickLabel,
  placeholder,
  noResults,
  groups,
  badgeOf,
  badgeLabel,
  open,
  onOpen,
  onClose,
}: RunningSolutionPickerProps<T>) {
  const pickedLifecycleId = useId();
  return (
    <>
      <Typography
        sx={{
          fontSize: fs.tableHead,
          fontWeight: 700,
          color: 'probe.textFaint',
          textTransform: 'uppercase',
          letterSpacing: '.05em',
          whiteSpace: 'nowrap',
        }}
      >
        {barLabel}
      </Typography>
      <Autocomplete
        options={options}
        groupBy={groups ? (option) => (option.lifecycle === 'live' ? groups.live : groups.simulation) : undefined}
        value={value}
        open={open}
        onOpen={onOpen}
        onClose={onClose}
        onChange={(_, picked) => onChange(picked)}
        getOptionLabel={(option) => option.name}
        isOptionEqualToValue={(option, picked) => option.id === picked.id}
        noOptionsText={noResults}
        sx={{ width: 280, flex: 'none' }}
        renderOption={({ key, ...optionProps }, option) => {
          const badge = badgeOf?.(option.id) ?? null;
          const badgeText = badge !== null && badgeLabel ? badgeLabel(badge) : undefined;
          return (
            <Box
              component="li"
              key={key}
              {...optionProps}
              sx={{ display: 'flex', justifyContent: 'space-between', gap: 1 }}
            >
              <Typography component="span" noWrap sx={{ fontSize: fs.bodyStrong, flex: 1 }}>
                {option.name}
              </Typography>
              {badge !== null && badge > 0 && (
                <Box
                  component="span"
                  data-testid="live-alarm-count"
                  title={badgeText}
                  aria-label={badgeText}
                  sx={{
                    flex: 'none',
                    minWidth: 18,
                    height: 16,
                    px: 0.625,
                    boxSizing: 'border-box',
                    borderRadius: '8px',
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    fontSize: fs.badge,
                    fontWeight: 700,
                    bgcolor: 'error.main',
                    color: 'error.contrastText',
                  }}
                >
                  {badge}
                </Box>
              )}
              <LifecycleChip lifecycle={option.lifecycle} small />
            </Box>
          );
        }}
        renderInput={(params) => (
          <TextField
            {...params}
            placeholder={placeholder}
            slotProps={{
              htmlInput: {
                ...params.inputProps,
                'aria-label': pickLabel,
                'aria-describedby': value ? pickedLifecycleId : undefined,
              },
              input: {
                ...params.InputProps,
                startAdornment: value ? (
                  <Box id={pickedLifecycleId} sx={{ ml: 0.5, display: 'inline-flex' }} data-testid="live-picked-lifecycle">
                    <LifecycleChip lifecycle={value.lifecycle} small />
                  </Box>
                ) : undefined,
              },
            }}
          />
        )}
      />
    </>
  );
}
