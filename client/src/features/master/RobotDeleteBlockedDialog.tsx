import { Button, Dialog, DialogActions, DialogContent, DialogTitle, Link, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';
import { WarningAmber } from '../../components/icons';
import type { Placement } from './robotPlacements';

interface Props {
  serial: string;
  /** The solutions that keep the robot from being deleted. */
  solutions: readonly Placement[];
  onClose: () => void;
}

/**
 * Screen shown in place of the delete confirmation while a live or running solution's assignments
 * name the robot: the server refuses the delete until they no longer do. Each solution opens from
 * here, as that is where the robot is taken out.
 *
 * Only a live solution has the robot on the floor, so only there is it cleared away first.
 */
export default function RobotDeleteBlockedDialog({ serial, solutions, onClose }: Props) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const live = solutions.some((s) => s.lifecycle === 'live');

  return (
    <Dialog open onClose={onClose} maxWidth="xs" fullWidth>
      <DialogTitle sx={{ pb: 1, display: 'flex', alignItems: 'flex-start', gap: 1.25 }}>
        <WarningAmber color="error" sx={{ fontSize: 20, mt: 0.25, flex: 'none' }} />
        <span>
          <Typography variant="subtitle1" component="span" fontWeight={700} lineHeight={1.45} display="block">
            {t('robots.instances.deleteBlocked.title')}
          </Typography>
          <Typography variant="caption" component="span" color="text.secondary" display="block">
            {serial}
          </Typography>
        </span>
      </DialogTitle>
      <DialogContent>
        <Stack spacing={1.5}>
          <Stack spacing={0.5}>
            <Typography variant="overline" color="probe.textFaint">
              {t('robots.instances.deleteBlocked.solutions')}
            </Typography>
            <Stack sx={{ border: 1, borderColor: 'divider', borderRadius: 1, overflow: 'hidden' }}>
              {solutions.map((solution) => (
                <Stack
                  key={solution.solution_id}
                  data-robot-held-by={solution.solution_id}
                  direction="row"
                  justifyContent="space-between"
                  alignItems="center"
                  spacing={1.5}
                  sx={{ px: 1.5, py: 1, borderColor: 'divider', '& + &': { borderTop: 1, borderColor: 'divider' } }}
                >
                  <Link
                    component={RouterLink}
                    to={`/solutions/${solution.solution_id}`}
                    variant="body2"
                    underline="hover"
                    sx={{ minWidth: 0, overflowWrap: 'anywhere' }}
                  >
                    {solution.solution_name}
                  </Link>
                  <Typography variant="caption" color="text.secondary" sx={{ flex: 'none' }}>
                    {t(`solutions.lifecycle.${solution.lifecycle}`, solution.lifecycle)}
                  </Typography>
                </Stack>
              ))}
            </Stack>
          </Stack>
          <Typography variant="body2">{t(`robots.instances.deleteBlocked.${live ? 'live' : 'running'}`)}</Typography>
        </Stack>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose} variant="outlined" color="inherit">
          {tc('action.close')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
