import { Button } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { ChevronRight as FoldedIcon, ExpandMore as UnfoldedIcon } from '../icons';
import { fs } from '../../theme/tokens';

/**
 * The one fold row of a detail card: "more properties (n)" with a chevron that points right while
 * folded and down while open. A detail keeps the few facts that tell items apart on its first
 * screen and folds the engineering ones under this row, so every detail folds the same way.
 */
export default function AdvancedToggle({
  open,
  count,
  onToggle,
}: {
  open: boolean;
  /** How many facts are folded, so the row says what it hides. */
  count: number;
  onToggle: () => void;
}) {
  const { t } = useTranslation('common');
  const Icon = open ? UnfoldedIcon : FoldedIcon;
  return (
    <Button
      color="inherit"
      startIcon={<Icon />}
      aria-expanded={open}
      onClick={onToggle}
      data-testid="detail-advanced-toggle"
      sx={{ color: 'text.secondary', fontSize: fs.label }}
    >
      {t('detail.advanced', { count })}
    </Button>
  );
}
