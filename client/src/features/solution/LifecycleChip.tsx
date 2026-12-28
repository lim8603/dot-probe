import { Box, Chip } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { fs } from '../../theme/tokens';
import { lifecycleChip } from './solutionMeta';

/**
 * A solution's lifecycle as one pill: live (real robots), simulation (a draft, which only ever
 * runs in simulation) or retired. The list rows, the detail header and the monitoring selector
 * draw the same pill, so the word, the dot and the fill all say the same thing everywhere.
 */
export default function LifecycleChip({
  lifecycle,
  small = false,
  decorative = false,
  testId,
}: {
  lifecycle: string;
  /** The row size used inside lists and selectors. */
  small?: boolean;
  /** Left out of the accessible name where the surrounding row already reads the status. */
  decorative?: boolean;
  testId?: string;
}) {
  const { t } = useTranslation('solution');
  const chip = lifecycleChip(lifecycle);
  return (
    <Chip
      aria-hidden={decorative || undefined}
      color={chip.color}
      variant={chip.variant}
      label={t(`solutions.lifecycle.${lifecycle}`, { defaultValue: lifecycle })}
      icon={<Box component="span" sx={{ width: 6, height: 6, borderRadius: '50%', bgcolor: 'currentColor' }} />}
      data-testid={testId}
      sx={{
        flex: 'none',
        fontWeight: 700,
        ...(small && { height: 20, fontSize: fs.tag }),
        '& .MuiChip-icon': { color: 'inherit', ml: small ? 0.75 : 1, mr: -0.25 },
      }}
    />
  );
}
