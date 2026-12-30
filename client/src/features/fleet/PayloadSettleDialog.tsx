import { useTranslation } from 'react-i18next';

import PayloadSettleFrame, { SensorLine, SettleEffect, type PayloadSettleActs } from './PayloadSettleFrame';
import type { RobotPayload } from './payloadMemory';

/** A person says whether a payload is aboard a robot of one slot, settling the fleet's memory. */
export default function PayloadSettleDialog({
  payload,
  aboard,
  held,
  ...acts
}: PayloadSettleActs & {
  payload: RobotPayload;
  /** What the person says is aboard. */
  aboard: boolean;
  /** Whether the console's held list names the robot. */
  held: boolean;
}) {
  const { t } = useTranslation('fleet');
  return (
    <PayloadSettleFrame
      {...acts}
      title={t(aboard ? 'payload.confirmAboardTitle' : 'payload.confirmEmptyTitle')}
      word={{ aboard }}
      held={held}
    >
      <SettleEffect remembered={payload.aboard} aboard={aboard} carries={aboard} />
      <SensorLine payload={payload} aboard={aboard} />
    </PayloadSettleFrame>
  );
}
