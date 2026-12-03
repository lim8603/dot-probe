import { useState } from 'react';
import { Box, Chip, Stack, TextField, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from '@mui/material';
import { alpha } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';
import { Cancel, WarningAmber } from '../../components/icons';
import { moveFocusInList } from '../../components/keyboard';
import { RIGHT_INPUT } from '../../components/master/fieldStyles';
import { unitAdornment } from '../../components/master/withUnit';
import { MONO_FONT } from '../../theme/theme';
import { fs, size } from '../../theme/tokens';
import { type ClockSource, type SettingsDraft, MAX_NTP_SERVERS, addNtpServer, toleranceOf } from './settingsDraft';

/**
 * NTP servers shown as chips in the field; the rest fold into a "+n" chip that names them in its
 * tooltip and, clicked, shows every chip wrapped in the field.
 */
const NTP_CHIPS_SHOWN = 2;

/**
 * The clock category's two settings, side by side: what the server's host keeps time by, and the
 * offsets at which a host reads as a warning and as an error (ADR-080).
 *
 * The time source keeps one field's height whichever way it is set: with `ntp` the site servers sit
 * in the field as chips, added with Enter and taken out with their X; with `self` the same place
 * says there is no outside reference, which stays in view as long as it is so.
 */
export default function ClockSettings({
  draft,
  onChange,
  readOnly,
}: {
  draft: SettingsDraft;
  onChange: (patch: Partial<SettingsDraft>) => void;
  readOnly: boolean;
}) {
  const { t } = useTranslation('solution');
  const [typed, setTyped] = useState('');
  const [refused, setRefused] = useState<string | null>(null);
  // Opened from the "+n" chip so a folded server can be taken out too; it stays open while shown.
  const [unfolded, setUnfolded] = useState(false);
  const shown = unfolded ? draft.ntpServers : draft.ntpServers.slice(0, NTP_CHIPS_SHOWN);
  const folded = unfolded ? [] : draft.ntpServers.slice(NTP_CHIPS_SHOWN);

  const add = () => {
    if (!typed.trim()) return;
    const result = addNtpServer(draft.ntpServers, typed);
    if ('refused' in result) {
      setRefused(t(`settings.clock.ntp.refused.${result.refused}`, { max: MAX_NTP_SERVERS }));
      return;
    }
    onChange({ ntpServers: result.list });
    setTyped('');
    setRefused(null);
  };

  const warnBad = draft.warnMs !== '' && toleranceOf(draft.warnMs) === null;
  const errorBad = draft.errorMs !== '' && toleranceOf(draft.errorMs) === null;
  const orderBad =
    !warnBad && !errorBad && Number(draft.warnMs) >= Number(draft.errorMs) && draft.warnMs !== '' && draft.errorMs !== '';

  return (
    <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(300px, 1fr))', gap: 3, alignItems: 'start' }}>
      <Stack spacing={1} data-settings-clock-source>
        <Stack direction="row" alignItems="center" spacing={1}>
          <Typography variant="subtitle2" component="h2" sx={{ flex: 1 }}>
            {t('settings.clock.source.title')}
          </Typography>
          <ToggleButtonGroup
            exclusive
            size="small"
            role="radiogroup"
            aria-label={t('settings.clock.source.title')}
            value={draft.source}
            disabled={readOnly}
            onChange={(_, next: ClockSource | null) => next && onChange({ source: next })}
            onKeyDown={(event) => moveFocusInList(event, 'radio')?.click()}
          >
            {(['ntp', 'self'] as const).map((source) => (
              <ToggleButton
                key={source}
                value={source}
                role="radio"
                aria-checked={draft.source === source}
                aria-pressed={undefined}
                tabIndex={draft.source === source ? 0 : -1}
              >
                {t(`settings.clock.source.${source}`)}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        </Stack>
        <Typography variant="caption" color="text.secondary">
          {draft.source === 'ntp'
            ? t('settings.clock.ntp.label', { count: draft.ntpServers.length, max: MAX_NTP_SERVERS })
            : t('settings.clock.source.reference')}
        </Typography>
        {draft.source === 'ntp' ? (
          <TextField
            value={typed}
            disabled={readOnly}
            placeholder={draft.ntpServers.length < MAX_NTP_SERVERS ? t('settings.clock.ntp.placeholder') : undefined}
            error={refused !== null}
            helperText={refused ?? undefined}
            onChange={(event) => {
              setTyped(event.target.value);
              setRefused(null);
            }}
            onKeyDown={(event) => {
              if (event.key !== 'Enter') return;
              event.preventDefault();
              add();
            }}
            // A server typed and left without Enter is added rather than dropped.
            onBlur={add}
            slotProps={{
              // Addresses are typed in the mono face; the placeholder is prose and keeps the body face.
              htmlInput: {
                'aria-label': t('settings.clock.ntp.add'),
                'data-settings-ntp-input': true,
                style: typed ? { fontFamily: MONO_FONT } : undefined,
              },
              input: {
                sx: unfolded ? { flexWrap: 'wrap', py: 0.5 } : undefined,
                startAdornment: (
                  <Stack
                    direction="row"
                    spacing={0.5}
                    useFlexGap
                    flexWrap={unfolded ? 'wrap' : 'nowrap'}
                    sx={{ flex: 'none', mr: 0.5, maxWidth: unfolded ? '100%' : '70%', minWidth: 0 }}
                  >
                    {shown.map((server) => (
                      <Chip
                        key={server}
                        size="small"
                        label={server}
                        data-settings-ntp-server={server}
                        onDelete={readOnly ? undefined : () => onChange({ ntpServers: draft.ntpServers.filter((s) => s !== server) })}
                        sx={{ fontFamily: MONO_FONT, minWidth: 0, borderRadius: 1 }}
                      />
                    ))}
                    {folded.length > 0 && (
                      <Tooltip title={folded.join(', ')}>
                        <Chip
                          size="small"
                          label={`+${folded.length}`}
                          data-settings-ntp-more
                          onClick={() => setUnfolded(true)}
                          sx={{ flex: 'none', borderRadius: 1 }}
                        />
                      </Tooltip>
                    )}
                  </Stack>
                ),
              },
            }}
          />
        ) : (
          <Stack
            direction="row"
            alignItems="center"
            spacing={1}
            data-settings-no-reference
            sx={{
              height: size['control-height'],
              px: 1.5,
              borderRadius: 1,
              border: 1,
              borderStyle: 'dashed',
              borderColor: 'warning.main',
              bgcolor: (theme) => alpha(theme.palette.warning.main, 0.1),
              color: 'probe.warningText',
            }}
          >
            <WarningAmber sx={{ fontSize: 16 }} />
            <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>{t('settings.clock.source.noReference')}</Typography>
          </Stack>
        )}
      </Stack>

      <Stack spacing={1} data-settings-clock-tolerance>
        <Typography variant="subtitle2" component="h2">
          {t('settings.clock.tolerance.title')}
        </Typography>
        <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 1.5 }}>
          {(
            [
              ['warnMs', WarningAmber, warnBad],
              ['errorMs', Cancel, errorBad || orderBad],
            ] as const
          ).map(([field, Icon, bad]) => (
            <TextField
              key={field}
              label={
                <Stack component="span" direction="row" alignItems="center" spacing={0.5}>
                  <Icon sx={{ fontSize: 14 }} />
                  <span>{t(`settings.clock.tolerance.${field}`)}</span>
                </Stack>
              }
              value={draft[field]}
              disabled={readOnly}
              error={bad}
              helperText={
                field === 'errorMs' && orderBad
                  ? t('settings.clock.tolerance.order')
                  : bad
                    ? t('settings.clock.tolerance.range', { max: '3,600,000' })
                    : undefined
              }
              onChange={(event) =>
                onChange(field === 'warnMs' ? { warnMs: event.target.value } : { errorMs: event.target.value })
              }
              slotProps={{
                htmlInput: {
                  ...RIGHT_INPUT.htmlInput,
                  inputMode: 'numeric',
                  'aria-label': t(`settings.clock.tolerance.${field}`),
                },
                input: { endAdornment: unitAdornment('ms') },
              }}
            />
          ))}
        </Box>
      </Stack>
    </Box>
  );
}
