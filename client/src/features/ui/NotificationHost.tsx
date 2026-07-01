import { Alert, Snackbar } from '@mui/material';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { notificationDismissed, type NotificationSeverity } from './uiSlice';

/** 심각도별 자동 닫힘 시간 (ui_spec §7.3). error 는 수동 닫기. */
const AUTO_HIDE_MS: Record<NotificationSeverity, number | null> = {
  success: 3000,
  info: 4000,
  warning: 5000,
  error: null,
};

/**
 * 전역 토스트 호스트 (ui_spec §7.3) — ui.notifications 큐를 MUI Snackbar 로 표시.
 * 여러 알림은 아래로 쌓여 각자 자동/수동으로 닫힌다.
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
          sx={{ mb: index * 7 }} // 여러 개를 위로 쌓기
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
