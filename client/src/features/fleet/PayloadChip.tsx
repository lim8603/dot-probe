import { useTranslation } from 'react-i18next';

import { Inventory2 as PackageIcon, WarningAmber as WarningIcon } from '../../components/icons';
import RosterChip from './RosterChip';

/**
 * A robot's payload mark in a list row (ADR-035): `laden` = the fleet remembers a
 * payload aboard, `mismatch` = its load sensor disagrees with that memory. A payload hold's chip
 * outranks it, so a caller shows this one only on a robot without a hold.
 */
export default function PayloadChip({ mark }: { mark: 'laden' | 'mismatch' }) {
  const { t } = useTranslation('fleet');
  const mismatch = mark === 'mismatch';
  return (
    <RosterChip
      icon={mismatch ? WarningIcon : PackageIcon}
      label={t(mismatch ? 'payload.mismatchChip' : 'payload.ladenChip')}
      warn={mismatch}
      data-payload-chip={mark}
    />
  );
}
