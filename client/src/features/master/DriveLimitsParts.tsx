import type { ReactNode } from 'react';
import { Alert, Box, Button, Chip, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { ChevronRight as FoldedIcon, DeleteOutline, ExpandMore as UnfoldedIcon } from '../../components/icons';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';
import { unitAdornment } from '../../components/master/withUnit';
import PickField from '../../components/master/PickField';
import { fs } from '../../theme/tokens';
import {
  DRIVE_AXES,
  type AxisKey,
  type AxisValues,
  type DeclaredDraft,
  type DraftErrors,
  type DriveLimitsOutcome,
  type VibrationBand,
  isLoadSource,
  sourceLabel,
} from './driveLimits';

const KEY_SX = { fontSize: fs.tableHead, fontWeight: 600, color: 'probe.textFaint', letterSpacing: '.03em', mb: 0.5 } as const;
const NUM_SX = { fontVariantNumeric: 'tabular-nums' } as const;
const AXIS_GRID_SX = { display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(150px, 1fr))', gap: '12px 16px' } as const;

/**
 * One titled block of a drive tab: a heading, an optional head action, then its body. With `fold` the
 * heading folds the body away, and `summary` says beside it what is in there.
 */
export function DriveSection({
  title,
  action,
  fold,
  children,
}: {
  title: string;
  action?: ReactNode;
  fold?: { open: boolean; summary: string; onToggle: () => void };
  children: ReactNode;
}) {
  const Chevron = fold?.open ? UnfoldedIcon : FoldedIcon;
  return (
    <Box sx={{ py: 1.75, '& + &': { borderTop: 1, borderColor: 'divider' } }}>
      <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ mb: 1.25, minHeight: 28 }}>
        {fold ? (
          <Stack
            direction="row"
            alignItems="center"
            spacing={0.5}
            {...buttonProps(fold.onToggle)}
            aria-expanded={fold.open}
            sx={{ ...FOCUS_RING, cursor: 'pointer', flex: 1, minWidth: 0 }}
          >
            <Chevron sx={{ fontSize: 18, color: 'text.secondary' }} />
            <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>{title}</Typography>
            <Typography sx={{ fontSize: fs.help, color: 'text.secondary', pl: 0.5 }}>{fold.summary}</Typography>
          </Stack>
        ) : (
          <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>{title}</Typography>
        )}
        {action}
      </Stack>
      {(!fold || fold.open) && children}
    </Box>
  );
}

/** A label above a value, as the property grid shows one, for the cells a drive tab adds. */
export function DriveCell({ label, children }: { label: ReactNode; children: ReactNode }) {
  return (
    <Box sx={{ minWidth: 0 }}>
      <Typography sx={KEY_SX}>{label}</Typography>
      {children}
    </Box>
  );
}

/**
 * The seven axes of one declaration. Read, only the axes said get a cell and the rest fold into
 * one line, since most declarations leave most axes empty; edited, all seven stand with their units
 * and no sample numbers, so an empty field does not read as a default.
 */
export function AxisValuesField({
  values,
  draft,
  errors,
  onChange,
  testId,
}: {
  values: AxisValues;
  /** Given = editing. */
  draft?: Record<AxisKey, string>;
  errors?: Partial<Record<AxisKey, 'limit'>>;
  onChange?: (key: AxisKey, value: string) => void;
  testId: string;
}) {
  const { t } = useTranslation('solution');
  if (draft) {
    return (
      <Box sx={AXIS_GRID_SX} data-testid={testId}>
        {DRIVE_AXES.map(({ key, unit }) => (
          <TextField
            key={key}
            label={t(`driveLimits.axis.${key}`)}
            value={draft[key]}
            onChange={(e) => onChange?.(key, e.target.value)}
            error={!!errors?.[key]}
            helperText={errors?.[key] ? t('driveLimits.validation.limit') : undefined}
            slotProps={{ htmlInput: { inputMode: 'decimal', 'data-axis': key }, input: { endAdornment: unitAdornment(unit) } }}
          />
        ))}
      </Box>
    );
  }
  const said = DRIVE_AXES.filter(({ key }) => values[key] != null);
  const blank = DRIVE_AXES.filter(({ key }) => values[key] == null).map(({ key }) => t(`driveLimits.axis.${key}`));
  return (
    <Box data-testid={testId}>
      {said.length > 0 && (
        <Box sx={{ ...AXIS_GRID_SX, mb: blank.length ? 1 : 0 }}>
          {said.map(({ key, unit }) => (
            <DriveCell key={key} label={t(`driveLimits.axis.${key}`)}>
              <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 500, ...NUM_SX }}>
                {values[key]}{' '}
                <Box component="span" sx={{ color: 'text.secondary', fontSize: fs.caption }}>
                  {unit}
                </Box>
              </Typography>
            </DriveCell>
          ))}
        </Box>
      )}
      <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>
        {said.length === 0 ? t('driveLimits.none') : blank.length > 0 ? t('driveLimits.blank', { axes: blank.join(' · ') }) : null}
      </Typography>
    </Box>
  );
}

const BAND_COLS = 'repeat(3, minmax(0, 1fr)) 40px';

/** Vibration bands: a table read, rows of three numbers with a remove button edited. */
export function BandsField({
  bands,
  draft,
  errors,
  onChange,
}: {
  bands: VibrationBand[];
  /** Given = editing. */
  draft?: DeclaredDraft['bands'];
  errors?: DraftErrors['bands'];
  onChange?: (bands: DeclaredDraft['bands']) => void;
}) {
  const { t } = useTranslation('solution');
  const rows = draft ?? bands.map((b) => ({ low: String(b.low_mps), high: String(b.high_mps), accel: String(b.min_accel_mps2) }));
  if (rows.length === 0) {
    return <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>{t('driveLimits.none')}</Typography>;
  }
  const head = (text: string) => (
    <Typography sx={{ ...KEY_SX, mb: 0, textAlign: 'right' }} noWrap>
      {text}
    </Typography>
  );
  return (
    <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1, maxWidth: 560 }} data-testid="drive-bands">
      <Box sx={{ display: 'grid', gridTemplateColumns: BAND_COLS, gap: 1.5, px: 1.5, py: 1, bgcolor: 'probe.bgSubtle' }}>
        {head(t('driveLimits.bands.low'))}
        {head(t('driveLimits.bands.high'))}
        {head(t('driveLimits.bands.accel'))}
        <span />
      </Box>
      {rows.map((row, i) => (
        <Box
          key={i}
          sx={{ display: 'grid', gridTemplateColumns: BAND_COLS, gap: 1.5, px: 1.5, py: 0.75, borderTop: 1, borderColor: 'divider', alignItems: 'center' }}
        >
          {(['low', 'high', 'accel'] as const).map((field) =>
            draft ? (
              <TextField
                key={field}
                size="small"
                value={row[field]}
                error={!!errors?.[i]}
                onChange={(e) => onChange?.(draft.map((r, j) => (j === i ? { ...r, [field]: e.target.value } : r)))}
                slotProps={{ htmlInput: { inputMode: 'decimal', 'aria-label': t(`driveLimits.bands.${field}`), style: { textAlign: 'right' } } }}
              />
            ) : (
              <Typography key={field} sx={{ fontSize: fs.body, textAlign: 'right', ...NUM_SX }}>
                {row[field]}
              </Typography>
            ),
          )}
          {draft ? (
            <RowIconButton title={t('driveLimits.bands.remove')} color="error" onClick={() => onChange?.(draft.filter((_, j) => j !== i))}>
              <DeleteOutline />
            </RowIconButton>
          ) : (
            <span />
          )}
          {draft && errors?.[i] && (
            <Typography sx={{ gridColumn: '1 / -1', fontSize: fs.caption, color: 'error.main' }}>
              {t(`driveLimits.validation.${errors[i]}`)}
            </Typography>
          )}
        </Box>
      ))}
    </Box>
  );
}

/** The head action that adds an empty band row while editing. */
export function AddBandButton({ onClick }: { onClick: () => void }) {
  const { t } = useTranslation('solution');
  return (
    <Button size="small" variant="outlined" color="inherit" onClick={onClick} data-testid="drive-band-add">
      {t('driveLimits.bands.add')}
    </Button>
  );
}

/**
 * "What would this robot drive by with this load": each axis, its limit and the source chip the
 * kernel names. The chip says the source in words; a load's own sources are filled as well, and
 * their numbers are bold, but the words come first. Nothing is worked out here.
 */
export function DriveLimitsTable({
  pickLabel,
  pickValue,
  options,
  onPick,
  outcome,
}: {
  pickLabel: string;
  pickValue: string;
  options: { value: string; label: string }[];
  onPick: (value: string) => void;
  /** `null` = nothing picked yet. */
  outcome: DriveLimitsOutcome | null;
}) {
  const { t } = useTranslation('solution');
  const cols = 'minmax(0, 1.2fr) minmax(0, 1fr) minmax(0, 1.4fr)';
  return (
    <DriveSection
      title={t('driveLimits.table.title')}
      action={
        <PickField
          value={pickValue}
          onChange={onPick}
          options={options.map((o) => ({ id: o.value, label: o.label }))}
          name={pickLabel}
          label={pickLabel}
          testId="drive-limits-pick"
          sx={{ minWidth: 200 }}
        />
      }
    >
      {outcome && !outcome.ok ? (
        <Alert severity="warning" icon={false} sx={{ py: 0.5 }}>
          <Typography variant="caption">{t('driveLimits.table.refused', { reason: outcome.reason })}</Typography>
        </Alert>
      ) : outcome ? (
        <Box sx={{ border: 1, borderColor: 'divider', borderRadius: 1 }} data-testid="drive-limits-table">
          <Box sx={{ display: 'grid', gridTemplateColumns: cols, gap: 1.5, px: 1.5, py: 1, bgcolor: 'probe.bgSubtle' }}>
            <Typography sx={{ ...KEY_SX, mb: 0 }}>{t('driveLimits.table.axis')}</Typography>
            <Typography sx={{ ...KEY_SX, mb: 0, textAlign: 'right' }}>{t('driveLimits.table.limit')}</Typography>
            <Typography sx={{ ...KEY_SX, mb: 0 }}>{t('driveLimits.table.source')}</Typography>
          </Box>
          {DRIVE_AXES.map(({ key, unit }) => {
            const limit = outcome.limits.axes[key] ?? null;
            const load = limit != null && isLoadSource(limit.source);
            return (
              <Box
                key={key}
                data-axis={key}
                sx={{ display: 'grid', gridTemplateColumns: cols, gap: 1.5, px: 1.5, py: 0.75, borderTop: 1, borderColor: 'divider', alignItems: 'center' }}
              >
                <Typography sx={{ fontSize: fs.body }}>{t(`driveLimits.axis.${key}`)}</Typography>
                <Typography sx={{ fontSize: fs.body, textAlign: 'right', fontWeight: load ? 700 : 400, ...NUM_SX }}>
                  {limit ? (
                    <>
                      {Number(limit.value.toFixed(3))}{' '}
                      <Box component="span" sx={{ color: 'text.secondary', fontSize: fs.caption, fontWeight: 400 }}>
                        {unit}
                      </Box>
                    </>
                  ) : (
                    '—'
                  )}
                </Typography>
                <Box>
                  {limit ? (
                    <Chip
                      size="small"
                      variant="outlined"
                      label={sourceLabel(t, limit.source)}
                      sx={{
                        height: 22,
                        fontSize: fs.chip,
                        maxWidth: '100%',
                        // A load's own source is filled; the words still say which it is.
                        ...(load && {
                          fontWeight: 700,
                          bgcolor: (theme) => (theme.palette.mode === 'dark' ? theme.palette.grey[800] : theme.palette.grey[200]),
                        }),
                      }}
                    />
                  ) : (
                    <Typography sx={{ fontSize: fs.caption, color: 'probe.textFaint' }}>{t('driveLimits.table.noSource')}</Typography>
                  )}
                </Box>
              </Box>
            );
          })}
        </Box>
      ) : null}
    </DriveSection>
  );
}
