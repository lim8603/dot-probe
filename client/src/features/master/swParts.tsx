import type { ReactNode } from 'react';
import { ButtonBase, Typography } from '@mui/material';
import type { SvgIconComponent } from '../../components/icons';

/**
 * Drill-down card: icon, one-line title and one line saying what the target shows. The three
 * tabs keep pointing at each other, so this is one shared piece.
 */
export function SwDrillCard({
  icon: Icon,
  label,
  sub,
  onClick,
}: {
  icon: SvgIconComponent;
  label: ReactNode;
  sub: ReactNode;
  onClick: () => void;
}) {
  return (
    <ButtonBase
      onClick={onClick}
      sx={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'flex-start',
        gap: 0.25,
        minWidth: 200,
        px: 1.75,
        py: 1.5,
        border: 1,
        borderColor: 'divider',
        borderRadius: 2,
        textAlign: 'left',
        '&:hover': { borderColor: 'primary.main', bgcolor: 'probe.bgSubtle' },
      }}
    >
      <Icon fontSize="small" color="primary" sx={{ mb: 0.5 }} />
      <Typography variant="subtitle2" component="span">
        {label}
      </Typography>
      <Typography variant="caption" component="span" color="probe.textFaint">
        {sub}
      </Typography>
    </ButtonBase>
  );
}
