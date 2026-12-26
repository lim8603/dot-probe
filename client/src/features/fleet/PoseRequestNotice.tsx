import { Stack, Tooltip, Typography } from '@mui/material';
import { useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import {
  CheckCircle as FoundIcon,
  HourglassEmpty as WaitingIcon,
  WarningAmber as WarningIcon,
} from '../../components/icons';
import { fs } from '../../theme/tokens';
import { useUserName } from '../auth/userNames';
import { localClockFrom } from './fleetRewind';
import { popupNotice } from './popupNotice';
import { poseStage, refusalWords, type PoseRequestLive } from './poseRequest';

/**
 * How the position last sent to the robot went, in its popup. Every console shows it, not only the one
 * that sent it: the person beside the robot and the one at the desk are often not the same.
 */
export default function PoseRequestNotice({
  request,
  localized,
  nowMs,
}: {
  request: PoseRequestLive | null;
  /** Whether the robot knows its position now. */
  localized: boolean;
  /** The fleet's wall clock. */
  nowMs: number;
}) {
  const { t } = useTranslation('fleet');
  const theme = useTheme();
  const sender = useUserName(request?.by ?? null);
  const stage = poseStage(request, localized, nowMs);
  if (!request || !stage) return null;

  const why = stage === 'refused' ? refusalWords(t, request) : null;
  const needsPerson = stage === 'refused' || stage === 'noAnswer' || stage === 'lost';
  const Icon = needsPerson ? WarningIcon : stage === 'found' ? FoundIcon : WaitingIcon;
  const tone = needsPerson ? 'warning.dark' : stage === 'found' ? 'success.main' : 'text.secondary';

  const words = [t(`poseSend.stage.${stage}`), why].filter(Boolean).join(' · ');
  // While the name is on its way, or when it could not be read, the id is not shown.
  const by = sender === undefined ? null : (sender ?? t('popup.unknownUser'));
  return (
    <Tooltip title={[words, by].filter(Boolean).join(' · ')}>
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.75}
        role="status"
        data-pose-request={stage}
        sx={needsPerson ? popupNotice(theme) : undefined}
      >
        <Icon sx={{ fontSize: 15, color: tone, flex: 'none' }} />
        <Typography noWrap sx={{ flex: 1, minWidth: 0, fontSize: fs.caption, fontWeight: 700, color: needsPerson ? 'warning.dark' : undefined }}>
          {words}
        </Typography>
        <Typography sx={{ flex: 'none', fontSize: fs.help, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }}>
          {localClockFrom(request.sent_ms, nowMs)}
        </Typography>
      </Stack>
    </Tooltip>
  );
}
