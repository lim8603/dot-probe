import { Box } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { Inventory2 as PackageIcon, WarningAmber as WarningIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';

/**
 * A robot's payload mark in a list row (ADR-035): `laden` = the fleet remembers a
 * payload aboard, `mismatch` = its load sensor disagrees with that memory. A payload hold's chip
 * outranks it, so a caller shows this one only on a robot without a hold.
 */
export default function PayloadChip({ mark }: { mark: 'laden' | 'mismatch' }) {
  const { t } = useTranslation('fleet');
  const mismatch = mark === 'mismatch';
  const Icon = mismatch ? WarningIcon : PackageIcon;
  return (
    <Box
      component="span"
      data-payload-chip={mark}
      sx={{
        flex: 'none',
        display: 'inline-flex',
        alignItems: 'center',
        gap: 0.375,
        px: 0.625,
        height: 17,
        borderRadius: 0.75,
        fontSize: fs.badge,
        fontWeight: 700,
        whiteSpace: 'nowrap',
        color: mismatch ? 'warning.dark' : 'text.secondary',
        border: '1px solid',
        borderColor: mismatch ? 'warning.dark' : 'divider',
      }}
    >
      <Icon sx={{ fontSize: 11 }} />
      {t(mismatch ? 'payload.mismatchChip' : 'payload.ladenChip')}
    </Box>
  );
}
