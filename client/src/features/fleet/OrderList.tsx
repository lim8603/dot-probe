import { memo, useCallback, useState } from 'react';
import { Alert, Box, Button, Stack, ToggleButton, ToggleButtonGroup, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { Schedule as ClockIcon } from '../../components/icons';
import EmptyState from '../../components/EmptyState';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { formatDateTime } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { localShort } from './fleetRewind';
import type { OrderLive } from './fleetTypes';
import HoldMissionDialog from './HoldMissionDialog';
import { PRIORITY_LEVELS, priorityLevel, type PriorityLevel } from './orderPriority';
import PayloadIdentityMark from './PayloadIdentityMark';
import { cancelRefusedWhy, cancelWaitsWhy, drawsAlike, givenAgainLine } from './orderRow';

export interface OrderListProps {
  /** Open orders to list, in the order to show them. */
  orders: OrderLive[];
  /** Whether these wait for a robot, whose priority can still change. */
  waiting: boolean;
  /** Runtime robot id to display name; null when unresolved. */
  robotName: (robotId: string) => string | null;
  /** Changes an order's priority; absent for a role that may not. Rejects with the fleet's reason. */
  onChangePriority?: (order: OrderLive, priority: PriorityLevel) => Promise<void>;
  /** The mission of an order a person may have held now; null where the fleet would refuse it. */
  holdableOf?: (order: OrderLive) => string | null;
  /** Has a mission held. Rejects with the fleet's reason. */
  onHold?: (order: OrderLive, missionId: string) => Promise<void>;
  /** Why nothing can be changed now (rewind); the buttons stay visible and disabled. */
  blockedReason?: string;
}

/** Orders under the order tab's "assigned" and "unassigned" cells: what is open now, not a timeline. */
export default function OrderList({
  orders,
  waiting,
  robotName,
  onChangePriority,
  holdableOf,
  onHold,
  blockedReason,
}: OrderListProps) {
  const { t } = useTranslation('fleet');
  const [changing, setChanging] = useState<OrderLive | null>(null);
  const label = t(waiting ? 'stats.unassigned' : 'stats.assigned');
  const pick = useCallback((order: OrderLive) => setChanging(order), []);
  const [holding, setHolding] = useState<{ order: OrderLive; missionId: string } | null>(null);
  const pickHold = useCallback((order: OrderLive, missionId: string) => setHolding({ order, missionId }), []);

  return (
    <>
      {orders.length === 0 ? (
        <EmptyState variant="line" title={t(waiting ? 'orderList.noneWaiting' : 'orderList.noneAssigned')} />
      ) : (
        <Stack spacing={0.75} role="list" aria-label={label}>
          {orders.map((order) => (
            <OrderRow
              key={order.order_id}
              order={order}
              cancelling={order.cancel_waits_for ? cancelWaitsWhy(t, order.cancel_waits_for, robotName) : null}
              givenAgain={order.given_again ? givenAgainLine(t, order.given_again, robotName) : null}
              onChange={waiting && onChangePriority ? pick : undefined}
              holdable={(onHold && holdableOf?.(order)) ?? null}
              onHold={pickHold}
              blockedReason={blockedReason}
            />
          ))}
        </Stack>
      )}
      {/* Kept apart from the rows: a robot may take the order while the question is on screen. */}
      {changing && onChangePriority && (
        <ChangePriorityDialog order={changing} onClose={() => setChanging(null)} onChange={onChangePriority} />
      )}
      {holding && onHold && (
        <HoldMissionDialog
          order={holding.order}
          onClose={() => setHolding(null)}
          onHold={() => onHold(holding.order, holding.missionId)}
        />
      )}
    </>
  );
}

const OrderRow = memo(
  function OrderRow({
    order,
    cancelling,
    givenAgain,
    onChange,
    holdable,
    onHold,
    blockedReason,
  }: {
    order: OrderLive;
    /** What the cancel under way waits for, in words; null when the order was not cancelled. */
    cancelling: string | null;
    /** That its work was given out again, in words; null when it never was. */
    givenAgain: string | null;
    onChange?: (order: OrderLive) => void;
    /** Its mission a person may have held, or null. */
    holdable: string | null;
    onHold: (order: OrderLive, missionId: string) => void;
    blockedReason?: string;
  }) {
    const { t } = useTranslation('fleet');
    const route = [order.origin, order.destination].filter(Boolean).join(' → ');
    // A recording made before the fleet said who set it leaves it out.
    const setBy = order.priority_by && order.priority_by !== 'order' ? order.priority_by : null;
    const refusal = order.cancel_refusal;
    return (
      <Stack
        role="listitem"
        data-order={order.external_id}
        spacing={0.5}
        sx={{ px: 1.25, py: 1, borderRadius: 2, border: '1px solid', borderColor: 'divider' }}
      >
        <Stack direction="row" spacing={1} alignItems="center" sx={{ minWidth: 0 }}>
          <Typography noWrap title={order.external_id} sx={{ fontSize: fs.label, fontWeight: 700, minWidth: 0, flex: 1 }}>
            {order.external_id}
          </Typography>
          <PriorityMark priority={order.priority} />
        </Stack>
        {(route || order.payload_type) && (
          <Typography noWrap title={route} sx={{ fontSize: fs.help, color: 'text.secondary' }}>
            {[route, order.payload_type].filter(Boolean).join(' · ')}
          </Typography>
        )}
        {order.payload_identity && (
          <Stack direction="row" spacing={0.75} sx={{ minWidth: 0 }}>
            <Typography sx={{ flex: 'none', fontSize: fs.help, color: 'probe.textFaint' }}>{t('payloadId.label')}</Typography>
            <PayloadIdentityMark identity={order.payload_identity} />
          </Stack>
        )}
        {/* Quiet: the fleet goes on with the order by itself, and nothing is asked of anybody. */}
        {givenAgain && (
          <Typography data-given-again={order.given_again?.times} sx={{ fontSize: fs.help, color: 'text.secondary', overflowWrap: 'anywhere' }}>
            {givenAgain}
          </Typography>
        )}
        {cancelling && (
          <Typography data-cancel-waits={order.cancel_waits_for?.cause} sx={{ fontSize: fs.help, overflowWrap: 'anywhere' }}>
            <Box component="span" sx={{ fontWeight: 700 }}>
              {t('orderList.cancelling')}
            </Box>
            {` · ${cancelling}`}
          </Typography>
        )}
        {order.destination_changed_from && (
          <Typography data-destination-changed sx={{ fontSize: fs.help, color: 'text.secondary', overflowWrap: 'anywhere' }}>
            {t('orderList.destinationChanged', { from: order.destination_changed_from })}
          </Typography>
        )}
        {refusal && (
          <Stack direction="row" spacing={1} alignItems="baseline" data-cancel-refused={refusal.reason} sx={{ minWidth: 0 }}>
            <Typography sx={{ fontSize: fs.help, minWidth: 0, flex: 1, overflowWrap: 'anywhere' }}>
              <Box component="span" sx={{ fontWeight: 700 }}>
                {t('orderList.cancelRefused')}
              </Box>
              {` · ${cancelRefusedWhy(t, refusal.reason)}`}
            </Typography>
            <Typography
              title={formatDateTime(refusal.at_ms)}
              sx={{ flex: 'none', fontSize: fs.help, color: 'probe.textFaint', fontVariantNumeric: 'tabular-nums' }}
            >
              {localShort(refusal.at_ms)}
            </Typography>
          </Stack>
        )}
        {(setBy || onChange || holdable) && (
          <Stack direction="row" spacing={1} alignItems="center" sx={{ minWidth: 0 }}>
            <Stack
              direction="row"
              spacing={0.5}
              alignItems="center"
              data-priority-by={order.priority_by}
              sx={{ flex: 1, minWidth: 0, color: 'text.secondary' }}
            >
              {/* The clock sets a level waiting raised apart from one somebody chose. */}
              {setBy === 'waiting' && <ClockIcon sx={{ fontSize: 13, flex: 'none' }} />}
              {setBy && (
                <Typography noWrap sx={{ fontSize: fs.help }}>
                  {t(`orderList.by.${setBy}`)}
                </Typography>
              )}
            </Stack>
            {onChange && (
              // A disabled button receives no pointer events, so the span carries the tooltip.
              <Tooltip placement="top" title={blockedReason ?? ''}>
                <Box component="span" sx={{ flex: 'none' }}>
                  <Button
                    size="small"
                    variant="outlined"
                    color="inherit"
                    disabled={blockedReason !== undefined}
                    data-change-priority
                    onClick={() => onChange(order)}
                    sx={{ fontSize: fs.help, whiteSpace: 'nowrap' }}
                  >
                    {t('orderList.change')}
                  </Button>
                </Box>
              </Tooltip>
            )}
            {holdable && (
              <Tooltip placement="top" title={blockedReason ?? ''}>
                <Box component="span" sx={{ flex: 'none' }}>
                  <Button
                    size="small"
                    variant="outlined"
                    color="inherit"
                    disabled={blockedReason !== undefined}
                    data-hold-mission
                    onClick={() => onHold(order, holdable)}
                    sx={{ fontSize: fs.help, whiteSpace: 'nowrap' }}
                  >
                    {t('orderList.hold')}
                  </Button>
                </Box>
              </Tooltip>
            )}
          </Stack>
        )}
      </Stack>
    );
  },
  (a, b) =>
    drawsAlike(a.order, b.order) &&
    a.cancelling === b.cancelling &&
    a.givenAgain === b.givenAgain &&
    a.onChange === b.onChange &&
    a.holdable === b.holdable &&
    a.onHold === b.onHold &&
    a.blockedReason === b.blockedReason,
);

/**
 * How urgent an order is, in words with a heavier frame for each level up. No status colour: an
 * urgent order is not something gone wrong, and red here would hide what is.
 */
function PriorityMark({ priority }: { priority: number }) {
  const { t } = useTranslation('fleet');
  const level = priorityLevel(priority);
  const word = level === null ? String(priority) : t(`orderList.level.${level}`);
  return (
    <Box
      component="span"
      data-priority={priority}
      aria-label={t('orderList.levelLabel', { level: word })}
      sx={{
        flex: 'none',
        px: 0.75,
        height: 18,
        display: 'inline-flex',
        alignItems: 'center',
        borderRadius: 1,
        fontSize: fs.badge,
        fontWeight: priority >= 2 ? 700 : 500,
        border: '1px solid',
        borderColor: priority >= 2 ? 'text.primary' : priority === 1 ? 'divider' : 'transparent',
        color: priority >= 3 ? 'background.paper' : priority === 2 ? 'text.primary' : 'text.secondary',
        bgcolor: priority >= 3 ? 'text.primary' : 'transparent',
      }}
    >
      {word}
    </Box>
  );
}

function ChangePriorityDialog({
  order,
  onClose,
  onChange,
}: {
  order: OrderLive;
  onClose: () => void;
  onChange: (order: OrderLive, priority: PriorityLevel) => Promise<void>;
}) {
  const { t } = useTranslation('fleet');
  const [level, setLevel] = useState<PriorityLevel | null>(priorityLevel(order.priority));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const raised = order.priority_by === 'waiting';
  // Choosing the level waiting raised it to is a change as well: it becomes the person's own.
  const unchanged = level === null || (level === order.priority && !raised);
  return (
    <FormDialogFrame
      open
      narrow
      title={t('orderList.change')}
      subtitle={order.external_id}
      onSubmit={(e) => {
        e.preventDefault();
        if (level === null) return;
        setBusy(true);
        setError(null);
        onChange(order, level)
          .then(onClose)
          .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitDisabled={unchanged}
      submitLabel={t('orderList.submit')}
      banner={
        error ? (
          <Alert severity="error" data-priority-failed sx={{ mb: 2 }}>
            {t('orderList.failed', { reason: error })}
          </Alert>
        ) : undefined
      }
    >
      <ToggleButtonGroup
        exclusive
        fullWidth
        value={level}
        aria-label={t('orderList.priority')}
        onChange={(_, next: PriorityLevel | null) => next !== null && setLevel(next)}
      >
        {PRIORITY_LEVELS.map((l) => (
          <ToggleButton key={l} value={l}>
            {t(`orderList.level.${l}`)}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
      {raised && (
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{t('orderList.raisedLine')}</Typography>
      )}
    </FormDialogFrame>
  );
}
