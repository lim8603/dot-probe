import { Link } from '@mui/material';
import { OpenInNew as OpenInNewIcon } from '../icons';
import { Link as RouterLink } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';

/**
 * Deep link from a master-data instance (robot or payload) to its live view in operations.
 *
 * Master data covers existence and registration only; live state (pose, battery,
 * localization) is not duplicated here, so the column is "Operations", not "Status".
 * Setting a robot's initial pose also happens in the operations view.
 */
export default function InstanceRuntimeLink({ to, label }: { to: string; label?: string }) {
  const { t } = useTranslation('solution');
  return (
    <Link
      component={RouterLink}
      to={to}
      onClick={(e) => e.stopPropagation()}
      underline="hover"
      sx={{ display: 'inline-flex', alignItems: 'center', gap: 0.5, fontSize: fs.body }}
    >
      {label ?? t('common.runtimeLink')}
      <OpenInNewIcon sx={{ fontSize: 15 }} />
    </Link>
  );
}
