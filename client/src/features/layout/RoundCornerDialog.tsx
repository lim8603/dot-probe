import { useState } from 'react';
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { CardRow, CardValue } from '../../components/master/CardRow';
import { COMBO_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import NumberField from '../../components/master/NumberField';
import { cornerPairs, cornerRemovable, roundCornerCommand } from './curveTools';
import type { EditorCommand } from './editorCommands';
import type { OverlayDocument } from './overlayTypes';

/** A radius a robot turns on comfortably at walking speed, metres; the dialog opens with it. */
const DEFAULT_RADIUS_M = 1;

/**
 * Rounds off the corner at a node: which corner (only when the node has several), the radius, the
 * transition at each end and whether the corner node goes. The tangent distance it needs shows as it
 * is typed, and the reason when it does not fit. See ADR-096.
 */
export default function RoundCornerDialog({
  open,
  doc,
  nodeId,
  nodeName,
  onClose,
  onApply,
}: {
  open: boolean;
  doc: OverlayDocument;
  nodeId: string;
  nodeName: (id: string) => string;
  onClose: () => void;
  /** Runs the rounding and selects the new curved link. */
  onApply: (command: EditorCommand, select: string) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const pairs = cornerPairs(doc, nodeId);
  const [pairIndex, setPairIndex] = useState(0);
  const [radius, setRadius] = useState<number | null>(DEFAULT_RADIUS_M);
  const [transition, setTransition] = useState<number | null>(0);
  const [removeCorner, setRemoveCorner] = useState(true);
  const pair = pairs[Math.min(pairIndex, pairs.length - 1)];
  if (!pair) return null;
  const [before, after] = pair;
  const removable = cornerRemovable(doc, { node: nodeId, before, after });
  const result = roundCornerCommand(doc, {
    node: nodeId,
    before,
    after,
    radius: radius ?? 0,
    transition: transition ?? 0,
    removeCorner: removeCorner && removable,
  });

  return (
    <Dialog open={open} onClose={onClose} maxWidth="xs" fullWidth data-testid="round-corner-dialog">
      <DialogTitle sx={{ pb: 0.5 }}>{t('layoutEditor.curveTools.roundCorner')}</DialogTitle>
      <DialogContent>
        <Stack spacing={1}>
          {pairs.length > 1 && (
            <CardRow label={t('layoutEditor.curveTools.corner')}>
              <TextField
                select
                fullWidth
                value={pairIndex}
                onChange={(event) => setPairIndex(Number(event.target.value))}
                slotProps={{
                  htmlInput: { 'data-testid': 'round-corner-pair' },
                  select: { SelectDisplayProps: { 'aria-label': t('layoutEditor.curveTools.corner') } },
                }}
                sx={COMBO_CHEVRON_LEFT_SX}
              >
                {pairs.map(([a, b], index) => (
                  <MenuItem key={`${a}-${b}`} value={index}>
                    {`${nodeName(a)} → ${nodeName(nodeId)} → ${nodeName(b)}`}
                  </MenuItem>
                ))}
              </TextField>
            </CardRow>
          )}
          <CardRow label={t('layoutEditor.curveTools.radius')}>
            <NumberField
              value={radius}
              unit="m"
              min={0}
              readOnly={false}
              testId="round-corner-radius"
              ariaLabel={t('layoutEditor.curveTools.radius')}
              onCommit={setRadius}
            />
          </CardRow>
          <CardRow label={t('layoutEditor.curveTools.transition')}>
            <Tooltip title={t('layoutEditor.curveTools.transitionHint')}>
              <span>
                <NumberField
                  value={transition}
                  unit="m"
                  min={0}
                  readOnly={false}
                  testId="round-corner-transition"
                  ariaLabel={t('layoutEditor.curveTools.transition')}
                  onCommit={setTransition}
                />
              </span>
            </Tooltip>
          </CardRow>
          <CardRow label={t('layoutEditor.curveTools.removeCorner')}>
            <Tooltip title={removable ? '' : t('layoutEditor.curveTools.removeCornerKept')}>
              <span>
                <Switch
                  checked={removeCorner && removable}
                  disabled={!removable}
                  onChange={(event) => setRemoveCorner(event.target.checked)}
                  slotProps={{ input: { role: 'switch', 'aria-label': t('layoutEditor.curveTools.removeCorner') } }}
                />
              </span>
            </Tooltip>
          </CardRow>
          {result.setback !== undefined && result.ok && (
            <CardRow label={t('layoutEditor.curveTools.setback')}>
              <CardValue>{`${result.setback.toFixed(2)} m`}</CardValue>
            </CardRow>
          )}
          {!result.ok && (
            <Typography variant="body2" color="error" data-testid="round-corner-reason">
              {t(`layoutEditor.curveTools.reason.${result.reason}`, { setback: result.setback?.toFixed(2) })}
            </Typography>
          )}
        </Stack>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button variant="outlined" color="inherit" onClick={onClose}>
          {tc('action.cancel')}
        </Button>
        <Button
          variant="contained"
          disabled={!result.ok}
          data-testid="round-corner-apply"
          onClick={() => {
            if (result.ok) onApply(result.command, result.select);
          }}
        >
          {t('layoutEditor.curveTools.apply')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
