import { ToggleButton, ToggleButtonGroup, Tooltip } from '@mui/material';
import { moveFocusInList } from '../keyboard';

export interface SourceOption<K extends string> {
  key: K;
  label: string;
  /** Field help, shown as a tooltip instead of on screen. */
  help?: string;
}

/**
 * Segmented "source" choice at the top of add dialogs (backgrounds, work instructions, job
 * templates). Showing the fields for the chosen side is the caller's job. `label` is not
 * shown; it names the group for assistive tech. Single choice, so the roles are radiogroup and radio.
 */
export default function SourceChoice<K extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: K;
  options: SourceOption<K>[];
  onChange: (key: K) => void;
}) {
  return (
    <ToggleButtonGroup
      exclusive
      fullWidth
      role="radiogroup"
      aria-label={label}
      value={value}
      onChange={(_, next: K | null) => next && onChange(next)}
      onKeyDown={(event) => moveFocusInList(event, 'radio')?.click()}
    >
      {options.map((option) => {
        const button = (
          <ToggleButton
            key={option.key}
            value={option.key}
            role="radio"
            aria-checked={value === option.key}
            aria-pressed={undefined}
            tabIndex={value === option.key ? 0 : -1}
          >
            {option.label}
          </ToggleButton>
        );
        return option.help ? (
          // `describeChild` sends the help to aria-describedby and keeps the button text as its name.
          <Tooltip key={option.key} title={option.help} describeChild>
            {button}
          </Tooltip>
        ) : (
          button
        );
      })}
    </ToggleButtonGroup>
  );
}
