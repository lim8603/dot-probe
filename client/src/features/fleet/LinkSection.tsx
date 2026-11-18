import { Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Wifi as WifiIcon } from '../../components/icons';
import HintLabel from '../../components/master/HintLabel';
import { fs } from '../../theme/tokens';
import type { LinkLive } from './fleetTypes';

/** A value the robot could not read. */
const NOT_READ = '—';

/** The medium's words, with `unknown` for any the console does not know. */
function mediumKey(medium: string): 'wifi' | 'cellular' | 'unknown' {
  return medium === 'wifi' || medium === 'cellular' ? medium : 'unknown';
}

function withUnit(value: number | null | undefined, unit: string): string {
  return typeof value === 'number' ? `${value} ${unit}` : NOT_READ;
}

function count(value: number | null | undefined): string {
  return typeof value === 'number' ? String(value) : NOT_READ;
}

/**
 * The robot popup's wireless link: the medium and signal on its header, then the numbers a person
 * checking a dead spot or a roaming robot reads, each as the robot reported it. The fleet judges
 * a weak link and raises its own alarm; nothing here draws a threshold of its own.
 *
 * The access point's BSSID and the cell id are left out: they are not read by eye, and the
 * count of moves between them says what a person needs from them.
 */
export default function LinkSection({ link }: { link: LinkLive }) {
  const { t } = useTranslation('fleet');
  const medium = mediumKey(link.medium);
  const cellular = medium === 'cellular';
  const rows: Array<{ key: string; label: string; hint: string; value: string }> = [
    {
      key: 'signal',
      label: t('link.signal'),
      hint: t(cellular ? 'link.signalCellular' : 'link.signalWifi'),
      value: withUnit(link.signal_dbm, 'dBm'),
    },
    {
      key: 'quality',
      label: t('link.quality'),
      hint: t(cellular ? 'link.qualityCellular' : 'link.qualityWifi'),
      value: withUnit(link.quality_db, 'dB'),
    },
    ...(cellular
      ? [{ key: 'rsrq', label: t('link.rsrq'), hint: t('link.rsrqHint'), value: withUnit(link.rsrq_db, 'dB') }]
      : []),
    {
      key: 'band',
      label: t(cellular ? 'link.band' : 'link.channel'),
      hint: t(cellular ? 'link.bandHint' : 'link.channelHint'),
      value: link.band ?? NOT_READ,
    },
    {
      key: 'errors',
      label: t('link.errors'),
      hint: t('link.sinceBoot'),
      value: t('link.errorsValue', { retries: count(link.retries), failures: count(link.failures) }),
    },
    {
      key: 'moves',
      label: t(cellular ? 'link.movesCellular' : 'link.movesWifi'),
      hint: t('link.sinceBoot'),
      value: count(link.attach_changes),
    },
  ];

  return (
    <Stack spacing={0.5} data-popup-link={medium}>
      <Stack direction="row" alignItems="center" spacing={0.75} sx={{ minWidth: 0 }}>
        <WifiIcon sx={{ fontSize: 15, color: 'probe.textFaint', flex: 'none' }} />
        <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary', flex: 1 }}>
          {t('link.title')}
        </Typography>
        <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, fontVariantNumeric: 'tabular-nums', flex: 'none' }}>
          {t(`link.medium.${medium}`)} · {withUnit(link.signal_dbm, 'dBm')}
        </Typography>
      </Stack>
      {rows.map((row) => (
        <Stack key={row.key} direction="row" alignItems="center" spacing={0.5} data-link-row={row.key} sx={{ minWidth: 0 }}>
          <Typography noWrap sx={{ fontSize: fs.help, color: 'text.secondary', pl: '21px', flex: 1, minWidth: 0 }}>
            <HintLabel label={row.label} hint={row.hint} />
          </Typography>
          <Typography noWrap sx={{ fontSize: fs.help, fontWeight: 600, fontVariantNumeric: 'tabular-nums', flex: 'none' }}>
            {row.value}
          </Typography>
        </Stack>
      ))}
    </Stack>
  );
}
