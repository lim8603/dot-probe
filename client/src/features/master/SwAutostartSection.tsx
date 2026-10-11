import { type ReactNode } from 'react';
import {
  Box,
  Chip,
  FormControlLabel,
  Stack,
  Switch,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { CardRow } from '../../components/master/CardRow';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import { unitAdornment } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import {
  AUTOSTART_FIELDS,
  draftValues,
  fieldValid,
  neighborsOf,
  type AutostartDraft,
  type AutostartField,
  type AutostartNeighbor,
  type AutostartValues,
  useAutostartFormat,
} from './swAutostart';

export interface SwAutostartSectionProps {
  /** The package-wide value. */
  base: AutostartValues;
  /**
   * An install's start options, absent on a package. `own` marks the fields the install sets for
   * itself; `effective` is what its agent gets.
   */
  install?: { effective: AutostartValues; own: Record<AutostartField, boolean> };
  /** The open edit, or `null` when the card reads. */
  draft: AutostartDraft | null;
  onDraft: (next: AutostartDraft) => void;
  /** Header chip: the hosts a package value reaches, or how many fields an install sets itself. */
  chip?: string;
  /** Who else starts on its own, for the start-order line; `scope` names where they are. */
  neighbors: { scope: 'host' | 'package'; rows: readonly AutostartNeighbor[] };
}

/**
 * The start options of a managed program, on a package card or on an install card.
 *
 * A package holds one value for every host that runs it. An install follows that value field by
 * field until it is switched to "this install only", and switching it back drops the install's
 * value. Reading shows which of the two each field comes from in words as well as weight, never
 * by colour alone. The start-order row names the programs started just before, together with and
 * just after this one, so a typed number is read against what it means. See ADR-048.
 */
export default function SwAutostartSection({
  base,
  install,
  draft,
  onDraft,
  chip,
  neighbors,
}: SwAutostartSectionProps) {
  const { t } = useTranslation('solution');
  const format = useAutostartFormat();
  const shown: AutostartValues = draft
    ? (draftValues(draft, base) ?? install?.effective ?? base)
    : (install?.effective ?? base);
  const own = draft?.own ?? install?.own;

  function setValue<K extends keyof AutostartDraft['values']>(key: K, value: AutostartDraft['values'][K]) {
    if (draft) onDraft({ ...draft, values: { ...draft.values, [key]: value } });
  }

  /** Turning a field to "this install only" starts it from the package value it was following. */
  function setOwn(key: AutostartField, on: boolean) {
    if (!draft) return;
    const values = { ...draft.values };
    if (on) {
      if (key === 'enabled' || key === 'after_agent_restart') values[key] = base[key];
      else values[key] = String(base[key]);
    }
    onDraft({ values, own: { ...draft.own, [key]: on } });
  }

  function editor(key: AutostartField, max: number | undefined): ReactNode {
    if (!draft) return null;
    if (key === 'enabled' || key === 'after_agent_restart') {
      return (
        <ToggleButtonGroup
          exclusive
          size="small"
          value={draft.values[key]}
          onChange={(_, next: boolean | null) => next !== null && setValue(key, next)}
          aria-label={t(`software.autostart.field.${key}`)}
        >
          <ToggleButton value sx={{ px: 1.5 }}>
            {t('software.autostart.on')}
          </ToggleButton>
          <ToggleButton value={false} sx={{ px: 1.5 }}>
            {t('software.autostart.off')}
          </ToggleButton>
        </ToggleButtonGroup>
      );
    }
    const valid = fieldValid(draft, key);
    return (
      <TextField
        size="small"
        value={draft.values[key]}
        error={!valid}
        helperText={valid ? undefined : t('software.autostart.range', { min: 0, max })}
        onChange={(e) => setValue(key, e.target.value)}
        sx={{ width: 120 }}
        slotProps={{
          htmlInput: {
            ...RIGHT_INPUT.htmlInput,
            inputMode: 'numeric',
            'aria-label': t(`software.autostart.field.${key}`),
            'data-testid': `autostart-${key}`,
          },
          input: key === 'start_delay_secs' ? { endAdornment: unitAdornment(t('software.autostart.seconds')) } : undefined,
        }}
      />
    );
  }

  function orderLine(): string | null {
    if (!shown.enabled || neighbors.rows.length === 0) return null;
    const near = neighborsOf(shown.start_order, neighbors.rows);
    const parts = [
      near.before.length > 0 && t('software.autostart.neighbors.before', { names: near.before.join(', ') }),
      near.together.length > 0 && t('software.autostart.neighbors.together', { names: near.together.join(', ') }),
      near.after.length > 0 && t('software.autostart.neighbors.after', { names: near.after.join(', ') }),
    ].filter(Boolean);
    return `${t(`software.autostart.neighbors.${neighbors.scope}`)} — ${parts.join(' · ')}`;
  }

  return (
    <Box sx={{ mb: 2.5 }} data-testid="autostart-section">
      <Stack direction="row" spacing={1} sx={{ alignItems: 'center', mb: 0.5 }}>
        <Typography variant="subtitle2">{t('software.autostart.title')}</Typography>
        {chip && <Chip size="small" variant="outlined" label={chip} sx={{ height: 20, fontSize: fs.tag }} />}
      </Stack>
      {AUTOSTART_FIELDS.map(({ key, max }) => {
        const owned = own?.[key] ?? true;
        const editing = !!draft && owned;
        const line = key === 'start_order' ? orderLine() : null;
        return (
          <Box key={key} sx={{ borderBottom: 1, borderColor: 'divider', py: 0.5 }} data-testid={`autostart-row-${key}`}>
            <CardRow
              labelWidth={150}
              label={
                <Tooltip title={t(`software.autostart.help.${key}`)}>
                  <span>{t(`software.autostart.field.${key}`)}</span>
                </Tooltip>
              }
            >
              <Stack sx={{ alignItems: 'flex-end', minWidth: 0 }}>
                <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
                  {editing ? (
                    editor(key, max)
                  ) : (
                    <Typography
                      sx={{
                        fontSize: fs.body,
                        fontWeight: install && !owned ? 400 : 600,
                        color: install && !owned ? 'text.secondary' : 'text.primary',
                        fontVariantNumeric: 'tabular-nums',
                      }}
                    >
                      {format(key, shown[key])}
                    </Typography>
                  )}
                  {install && !draft && (
                    <Chip
                      size="small"
                      variant="outlined"
                      color={owned ? 'primary' : 'default'}
                      label={owned ? t('software.autostart.own') : t('software.autostart.common')}
                      sx={{ height: 20, fontSize: fs.tag }}
                    />
                  )}
                  {install && draft && (
                    <FormControlLabel
                      sx={{ mr: 0, ml: 1 }}
                      control={
                        <Switch
                          size="small"
                          checked={owned}
                          onChange={(e) => setOwn(key, e.target.checked)}
                          slotProps={{ input: { 'aria-label': `${t(`software.autostart.field.${key}`)} — ${t('software.autostart.own')}` } }}
                        />
                      }
                      label={<Typography sx={{ fontSize: fs.label }}>{t('software.autostart.own')}</Typography>}
                    />
                  )}
                </Stack>
                {install && owned && (
                  <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                    {t('software.autostart.commonValue', { value: format(key, base[key]) })}
                  </Typography>
                )}
                {line && (
                  <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }} data-testid="autostart-neighbors">
                    {line}
                  </Typography>
                )}
              </Stack>
            </CardRow>
          </Box>
        );
      })}
    </Box>
  );
}
