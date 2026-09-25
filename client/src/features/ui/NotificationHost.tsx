import { Alert, Snackbar } from '@mui/material';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { notificationDismissed, type NotificationSeverity } from './uiSlice';

/** Auto-hide time per severity in ms; `null` (error) means the user closes it. */
const AUTO_HIDE_MS: Record<NotificationSeverity, number | null> = {
  success: 3000,
  info: 4000,
  warning: 5000,
  error: null,
};

/**
 * Global toast host: renders the `ui.notifications` queue as MUI Snackbars.
 * Several toasts stack upward from the bottom-right, each closing on its own.
 */
export default function NotificationHost() {
  const notifications = useAppSelector((s) => s.ui.notifications);
  const dispatch = useAppDispatch();

  return (
    <>
      {notifications.map((n, index) => (
        <Snackbar
          key={n.id}
          open
          anchorOrigin={{ vertical: 'bottom', horizontal: 'right' }}
          autoHideDuration={AUTO_HIDE_MS[n.severity]}
          onClose={(_, reason) => {
            if (reason === 'clickaway') return;
            dispatch(notificationDismissed(n.id));
          }}
          sx={{ mb: index * 7 }} // Stack upward.
        >
          <Alert
            severity={n.severity}
            variant="filled"
            onClose={() => dispatch(notificationDismissed(n.id))}
            sx={{ width: '100%' }}
          >
            {n.message}
          </Alert>
        </Snackbar>
      ))}
    </>
  );
}
