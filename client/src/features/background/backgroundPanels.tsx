/** Right-hand panels of the background editor, one per tool. Rows use the shared `CardRow`. */
import { useState, type ReactNode } from 'react';
import { Box, Button, MenuItem, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Add as AddIcon, DeleteOutline as DeleteIcon, MyLocation as CoordinateIcon, Straighten as MeasureIcon } from '../../components/icons';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { CardRow, CardValue } from '../../components/master/CardRow';
import { COMBO_CHEVRON_LEFT_SX } from '../../components/master/fieldStyles';
import NumberField from '../../components/master/NumberField';
import {
  addLayer,
  type BackgroundDoc,
  type EditorLayer,
  type EditorSegment,
  type EditorSource,
  type LayerSemantic,
  layerNameProblem,
  newId,
  nextLayerName,
  removeLayer,
  SNAP_GRID_M,
  updateLayer,
  updateSegment,
} from './backgroundDoc';
import {
  applyCrs,
  bearing,
  type CrsParams,
  distance,
  fmt,
  invertCrs,
  nearestAxis,
  normalizeDegrees,
  type Point,
  rescale,
  rotateTo,
  rotationOf,
  sameCrs,
} from './crs';
import { fs } from '../../theme/tokens';

const LABEL = 84;

export type PickKind = 'origin' | 'scale' | 'rotate';
export interface PickState {
  kind: PickKind;
  /** First point of a two-point pick (drawing coordinates); `null` until picked. */
  first: Point | null;
}

/** Semantic labels and line pattern names, written as literals: computed keys widen the type. */
const SEMANTICS = [
  { value: 'structure', label: 'backgrounds.import.semantics.structure', pattern: 'backgrounds.editor.layers.pattern.structure' },
  { value: 'drawing', label: 'backgrounds.import.semantics.drawing', pattern: 'backgrounds.editor.layers.pattern.drawing' },
  { value: 'excluded', label: 'backgrounds.import.semantics.excluded', pattern: 'backgrounds.editor.layers.pattern.excluded' },
] as const satisfies readonly { value: LayerSemantic; label: string; pattern: string }[];

function PanelHead({ title, badge }: { title: string; badge?: ReactNode }) {
  return (
    <Stack direction="row" alignItems="center" spacing={1} sx={{ px: 1.75, py: 1.5, borderBottom: 1, borderColor: 'divider', bgcolor: 'action.hover' }}>
      <Typography sx={{ fontSize: fs.body, fontWeight: 700 }}>{title}</Typography>
      {badge !== undefined && (
        <Typography sx={{ fontSize: fs.help, fontWeight: 700, color: 'primary.main' }} data-testid="panel-badge">
          {badge}
        </Typography>
      )}
    </Stack>
  );
}

function PanelBlock({ title, action, children }: { title?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <Box sx={{ px: 1.75, pt: 1.5, pb: 1, borderBottom: 1, borderColor: 'divider' }}>
      {(title || action) && (
        <Stack direction="row" alignItems="center" justifyContent="space-between" sx={{ mb: 0.5, minHeight: 26 }}>
          <Typography sx={{ fontSize: fs.caption, fontWeight: 700, color: 'text.secondary' }}>{title}</Typography>
          {action}
        </Stack>
      )}
      {children}
    </Box>
  );
}

function LayerSelect({
  layers,
  value,
  onChange,
  readOnly,
  ariaLabel,
  testId,
}: {
  layers: EditorLayer[];
  value: string;
  onChange: (layerId: string) => void;
  readOnly?: boolean;
  ariaLabel: string;
  testId: string;
}) {
  return (
    <TextField
      select
      fullWidth
      value={value}
      disabled={readOnly}
      onChange={(event) => onChange(event.target.value)}
      sx={COMBO_CHEVRON_LEFT_SX}
      slotProps={{ select: { SelectDisplayProps: { 'aria-label': ariaLabel, 'data-testid': testId } as React.HTMLAttributes<HTMLDivElement> } }}
    >
      {layers.map((layer) => (
        <MenuItem key={layer.id} value={layer.id}>
          {layer.name}
        </MenuItem>
      ))}
    </TextField>
  );
}

/** Select tool: the chosen segment's layer, both endpoints (site metres) and length. */
export function SegmentPanel({
  doc,
  segment,
  readOnly,
  onChange,
  onDelete,
}: {
  doc: BackgroundDoc;
  segment: EditorSegment | null;
  readOnly: boolean;
  onChange: (source: EditorSource) => void;
  onDelete: () => void;
}) {
  const { t } = useTranslation('solution');
  if (!segment) {
    return (
      <>
        <PanelHead title={t('backgrounds.editor.segment.title')} />
        <Typography variant="body2" color="probe.textFaint" sx={{ p: 1.75 }}>
          {t('backgrounds.editor.segment.none')}
        </Typography>
      </>
    );
  }
  const start = applyCrs(doc.crs, segment.x1, segment.y1);
  const end = applyCrs(doc.crs, segment.x2, segment.y2);
  // Fields read and write site metres; the document stores drawing coordinates.
  const moveEnd = (which: 1 | 2, site: Point) => {
    const at = invertCrs(doc.crs, site);
    onChange(updateSegment(doc.source, segment.id, which === 1 ? { x1: at.x, y1: at.y } : { x2: at.x, y2: at.y }));
  };
  const axisRow = (which: 1 | 2, axis: 'x' | 'y', point: Point, label: string) => (
    <CardRow label={axis.toUpperCase()} labelWidth={LABEL}>
      <NumberField
        value={point[axis]}
        unit="m"
        readOnly={readOnly}
        ariaLabel={label}
        testId={`segment-${which === 1 ? 'start' : 'end'}-${axis}`}
        onCommit={(next) => next !== null && moveEnd(which, { ...point, [axis]: next })}
      />
    </CardRow>
  );
  return (
    <>
      <PanelHead title={t('backgrounds.editor.segment.title')} />
      <PanelBlock>
        <CardRow label={t('backgrounds.editor.segment.layer')} labelWidth={LABEL}>
          <LayerSelect
            layers={doc.source.layers}
            value={segment.layerId}
            readOnly={readOnly}
            ariaLabel={t('backgrounds.editor.segment.layer')}
            testId="segment-layer"
            onChange={(layerId) => onChange(updateSegment(doc.source, segment.id, { layerId }))}
          />
        </CardRow>
      </PanelBlock>
      <PanelBlock title={t('backgrounds.editor.segment.start')}>
        {axisRow(1, 'x', start, t('backgrounds.editor.segment.startX'))}
        {axisRow(1, 'y', start, t('backgrounds.editor.segment.startY'))}
      </PanelBlock>
      <PanelBlock title={t('backgrounds.editor.segment.end')}>
        {axisRow(2, 'x', end, t('backgrounds.editor.segment.endX'))}
        {axisRow(2, 'y', end, t('backgrounds.editor.segment.endY'))}
      </PanelBlock>
      <PanelBlock>
        <CardRow label={t('backgrounds.editor.segment.length')} labelWidth={LABEL} testId="segment-length">
          <CardValue>{`${fmt(distance(start, end))} m`}</CardValue>
        </CardRow>
      </PanelBlock>
      {!readOnly && (
        <Box sx={{ p: 1.75 }}>
          <Button variant="outlined" color="error" onClick={onDelete} data-testid="segment-delete">
            {t('backgrounds.editor.segment.delete')}
          </Button>
        </Box>
      )}
    </>
  );
}

/** Segment tool: which layer to draw on and what the snap attaches to. */
export function SegmentDrawPanel({
  layers,
  layerId,
  snap,
  onLayer,
}: {
  layers: EditorLayer[];
  layerId: string;
  snap: boolean;
  onLayer: (layerId: string) => void;
}) {
  const { t } = useTranslation('solution');
  return (
    <>
      <PanelHead title={t('backgrounds.editor.segment.drawTitle')} />
      <PanelBlock>
        <CardRow label={t('backgrounds.editor.segment.drawLayer')} labelWidth={LABEL}>
          <LayerSelect layers={layers} value={layerId} ariaLabel={t('backgrounds.editor.segment.drawLayer')} testId="segment-draw-layer" onChange={onLayer} />
        </CardRow>
        <CardRow label={t('backgrounds.editor.segment.snap')} labelWidth={LABEL} testId="segment-snap">
          <CardValue>{snap ? t('backgrounds.editor.segment.snapOn', { metres: fmt(SNAP_GRID_M) }) : t('backgrounds.editor.segment.snapOff')}</CardValue>
        </CardRow>
      </PanelBlock>
    </>
  );
}

/**
 * One layer name field: holds a draft and commits on Enter or blur. A name breaking the
 * server rule is not committed and the reason is shown.
 */
function LayerNameField({ source, layer, readOnly, onCommit }: { source: EditorSource; layer: EditorLayer; readOnly: boolean; onCommit: (name: string) => void }) {
  const { t } = useTranslation('solution');
  const [draft, setDraft] = useState<string | null>(null);
  const problem = draft === null ? null : layerNameProblem(source, layer.id, draft);
  const commit = () => {
    if (draft === null) return;
    if (problem) return;
    const next = draft.trim();
    setDraft(null);
    if (next !== layer.name) onCommit(next);
  };
  return (
    <TextField
      fullWidth
      value={draft ?? layer.name}
      disabled={readOnly}
      error={!!problem}
      helperText={problem === 'empty' ? t('backgrounds.editor.layers.nameEmpty') : problem === 'duplicate' ? t('backgrounds.editor.layers.nameDuplicate') : undefined}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        else if (event.key === 'Escape') setDraft(null);
      }}
      slotProps={{ htmlInput: { 'aria-label': t('backgrounds.editor.layers.name'), 'data-testid': `layer-name-${layer.id}`, sx: { py: 0.5, fontSize: fs.body, fontWeight: 600 } } }}
    />
  );
}

/**
 * Layer tool: lists the real layers as they are. The semantic decides the line pattern and
 * whether the layer reaches the tiles.
 */
export function LayerPanel({
  source,
  hidden,
  readOnly,
  onChange,
  onToggleHidden,
}: {
  source: EditorSource;
  hidden: ReadonlySet<string>;
  readOnly: boolean;
  onChange: (source: EditorSource) => void;
  onToggleHidden: (layerId: string) => void;
}) {
  const { t } = useTranslation('solution');
  const counts = new Map<string, number>();
  for (const segment of source.segments) counts.set(segment.layerId, (counts.get(segment.layerId) ?? 0) + 1);
  const last = source.layers.length <= 1;
  return (
    <>
      <PanelHead title={t('backgrounds.editor.layers.title')} badge={source.layers.length} />
      {source.layers.map((layer) => {
        const semantic = SEMANTICS.find((item) => item.value === layer.semantic) ?? SEMANTICS[1];
        const off = hidden.has(layer.id);
        return (
          <Box key={layer.id} sx={{ px: 1.75, py: 1.25, borderBottom: 1, borderColor: 'divider', opacity: off ? 0.55 : 1 }} data-testid={`layer-row-${layer.id}`}>
            <Stack direction="row" spacing={0.75} alignItems="flex-start">
              <LayerNameField source={source} layer={layer} readOnly={readOnly} onCommit={(name) => onChange(updateLayer(source, layer.id, { name }))} />
              {!readOnly && (
                <RowIconButton
                  title={t('backgrounds.editor.layers.delete')}
                  tooltip={last ? t('backgrounds.editor.layers.deleteLast') : undefined}
                  color="error"
                  disabled={last}
                  data-testid={`layer-delete-${layer.id}`}
                  onClick={() => onChange(removeLayer(source, layer.id))}
                >
                  <DeleteIcon />
                </RowIconButton>
              )}
            </Stack>
            <Stack direction="row" spacing={1} alignItems="center" sx={{ mt: 0.75 }}>
              <Typography sx={{ flex: 1, minWidth: 0, fontSize: fs.help, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }} noWrap>
                {t('backgrounds.editor.layers.meta', { n: counts.get(layer.id) ?? 0, pattern: t(semantic.pattern) })}
              </Typography>
              <TextField
                select
                value={layer.semantic}
                disabled={readOnly}
                onChange={(event) => onChange(updateLayer(source, layer.id, { semantic: event.target.value as LayerSemantic }))}
                sx={{ width: 118, '& .MuiSelect-select': { py: 0.5, fontSize: fs.label } }}
                slotProps={{
                  select: {
                    SelectDisplayProps: { 'aria-label': t('backgrounds.editor.layers.semantic'), 'data-testid': `layer-semantic-${layer.id}` } as React.HTMLAttributes<HTMLDivElement>,
                  },
                }}
              >
                {SEMANTICS.map((item) => (
                  <MenuItem key={item.value} value={item.value}>
                    {t(item.label)}
                  </MenuItem>
                ))}
              </TextField>
              <Button
                variant="outlined"
                color="inherit"
                aria-pressed={off}
                data-testid={`layer-hide-${layer.id}`}
                onClick={() => onToggleHidden(layer.id)}
                sx={{ minWidth: 0, px: 1, py: 0.125, fontSize: fs.tag, whiteSpace: 'nowrap' }}
              >
                {off ? t('backgrounds.editor.layers.show') : t('backgrounds.editor.layers.hide')}
              </Button>
            </Stack>
          </Box>
        );
      })}
      {!readOnly && (
        <Box sx={{ p: 1.75 }}>
          <Button
            variant="outlined"
            color="inherit"
            startIcon={<AddIcon />}
            data-testid="layer-add"
            onClick={() =>
              onChange(addLayer(source, { id: newId('layer'), name: nextLayerName(source, t('backgrounds.editor.layers.newName')), semantic: 'drawing' }))
            }
          >
            {t('backgrounds.editor.layers.add')}
          </Button>
        </Box>
      )}
    </>
  );
}

function SpanLine({ points }: { points: Point[] }) {
  const { t } = useTranslation('solution');
  return (
    <Typography sx={{ fontSize: fs.caption, fontWeight: 600, color: 'primary.main', fontVariantNumeric: 'tabular-nums', py: 0.5 }} data-testid="calibrate-span">
      {t('backgrounds.editor.calibrate.span', { x1: fmt(points[0].x, 2), y1: fmt(points[0].y, 2), x2: fmt(points[1].x, 2), y2: fmt(points[1].y, 2) })}
    </Typography>
  );
}

/**
 * Calibration tool: origin, scale and rotation are three components of one transform, hence
 * one panel.
 */
export function CalibratePanel({
  crs,
  baseline,
  readOnly,
  pick,
  scaleSite,
  rotateSite,
  onPick,
  onCrs,
}: {
  crs: CrsParams;
  baseline: CrsParams;
  readOnly: boolean;
  pick: PickState | null;
  /**
   * The two picked points (site metres); anchored to the drawing, so they move with the
   * calibration.
   */
  scaleSite: Point[] | null;
  rotateSite: Point[] | null;
  onPick: (kind: PickKind) => void;
  onCrs: (crs: CrsParams | null) => void;
}) {
  const { t } = useTranslation('solution');
  const pickButton = (kind: PickKind, icon: ReactNode, label: string) =>
    readOnly ? null : (
      <Button
        variant="outlined"
        color={pick?.kind === kind ? 'primary' : 'inherit'}
        startIcon={icon}
        aria-pressed={pick?.kind === kind}
        data-testid={`calibrate-pick-${kind}`}
        onClick={() => onPick(kind)}
        sx={{ whiteSpace: 'nowrap', py: 0.125, fontSize: fs.tag }}
      >
        {pick?.kind === kind ? t('backgrounds.editor.calibrate.cancelPick') : label}
      </Button>
    );
  return (
    <>
      <PanelHead title={t('backgrounds.editor.calibrate.title')} />
      <PanelBlock title={t('backgrounds.editor.calibrate.origin')} action={pickButton('origin', <CoordinateIcon sx={{ fontSize: 13 }} />, t('backgrounds.editor.calibrate.pickPoint'))}>
        <CardRow label="X" labelWidth={LABEL}>
          <NumberField
            value={crs.origin_x}
            unit="m"
            readOnly={readOnly}
            ariaLabel={t('backgrounds.editor.calibrate.originX')}
            testId="calibrate-origin-x"
            onCommit={(next) => next !== null && onCrs({ ...crs, origin_x: next })}
          />
        </CardRow>
        <CardRow label="Y" labelWidth={LABEL}>
          <NumberField
            value={crs.origin_y}
            unit="m"
            readOnly={readOnly}
            ariaLabel={t('backgrounds.editor.calibrate.originY')}
            testId="calibrate-origin-y"
            onCommit={(next) => next !== null && onCrs({ ...crs, origin_y: next })}
          />
        </CardRow>
      </PanelBlock>

      <PanelBlock title={t('backgrounds.editor.calibrate.scale')} action={pickButton('scale', <MeasureIcon sx={{ fontSize: 13 }} />, t('backgrounds.editor.calibrate.pickTwo'))}>
        {scaleSite && (
          <>
            <SpanLine points={scaleSite} />
            <CardRow label={t('backgrounds.editor.calibrate.measured')} labelWidth={LABEL}>
              <NumberField
                value={distance(scaleSite[0], scaleSite[1])}
                unit="m"
                readOnly={readOnly}
                ariaLabel={t('backgrounds.editor.calibrate.measured')}
                testId="calibrate-measured"
                onCommit={(next) => next !== null && onCrs(rescale(crs, scaleSite[0], scaleSite[1], next))}
              />
            </CardRow>
          </>
        )}
        <CardRow label={t('backgrounds.editor.calibrate.unit')} labelWidth={LABEL} testId="calibrate-unit">
          <CardValue>{t('backgrounds.editor.calibrate.unitValue', { metres: fmt(crs.unit_scale, 6) })}</CardValue>
        </CardRow>
      </PanelBlock>

      <PanelBlock title={t('backgrounds.editor.calibrate.rotation')} action={pickButton('rotate', <MeasureIcon sx={{ fontSize: 13 }} />, t('backgrounds.editor.calibrate.pickTwo'))}>
        {rotateSite && (
          <>
            <SpanLine points={rotateSite} />
            <CardRow label={t('backgrounds.editor.calibrate.alignTo')} labelWidth={LABEL}>
              <NumberField
                // Empty value with the nearest site axis as placeholder, so entering the same number still
                // applies.
                key={`${rotationOf(crs)}`}
                value={null}
                placeholder={fmt(nearestAxis(bearing(rotateSite[0], rotateSite[1])), 2)}
                unit="°"
                readOnly={readOnly}
                ariaLabel={t('backgrounds.editor.calibrate.alignTo')}
                testId="calibrate-align"
                onCommit={(next) => next !== null && onCrs(rotateTo(crs, rotateSite[0], rotateSite[1], next))}
              />
            </CardRow>
          </>
        )}
        <CardRow label="θ" labelWidth={LABEL}>
          <NumberField
            value={rotationOf(crs)}
            unit="°"
            readOnly={readOnly}
            ariaLabel={t('backgrounds.editor.calibrate.rotation')}
            testId="calibrate-rotation"
            onCommit={(next) => next !== null && onCrs({ ...crs, rotation_deg: normalizeDegrees(next) })}
          />
        </CardRow>
      </PanelBlock>

      {!readOnly && (
        <Box sx={{ p: 1.75 }}>
          <Button variant="outlined" color="inherit" disabled={sameCrs(crs, baseline)} onClick={() => onCrs(baseline)} data-testid="calibrate-reset">
            {t('backgrounds.editor.calibrate.reset')}
          </Button>
        </Box>
      )}
    </>
  );
}
