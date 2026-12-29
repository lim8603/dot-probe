import { useState } from 'react';
import {
  Button,
  Chip,
  FormControlLabel,
  IconButton,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Add, Close, Remove } from '../icons';
import {
  type CellArray,
  type DimLimits,
  dimLimit,
  resizeCellArray,
  resizeList,
  setAllPayloads,
  setCellMode,
  slotFacesText,
  summarizeCellArray,
  updateCell,
} from './cellArray';
import PortLayout from './PortLayout';
import { PortDirectionField, PortOffsetField } from './portFields';
import SlotPayloadField, { type PayloadOption } from './SlotPayloadField';
import SlotPlaceFields from './SlotPlaceFields';

const DIMS = ['rows', 'cols', 'levels'] as const;
type Dim = (typeof DIMS)[number];

/**
 * Cell array editor for robot load slots and equipment type port arrays.
 *
 * Rows, columns and levels change only through steppers; single cells are never deleted.
 * The grid thumbnail shows keys as-is (labels would hide them); clicking a cell edits its
 * label and enabled flag below. Disabled cells combine hatching, a dashed border,
 * strikethrough and text, because hatching alone reads as a grey tile at 24px.
 *
 * `cellKind="port"` edits an equipment type's port array: each cell also declares direction
 * and offset, copied to an instance's ports when it is registered. Robot load slots instead
 * name the payload types they take when `payloadOptions` is given, and say where they sit on the
 * body and which sides they are loaded through. See ADR-066, ADR-086, ADR-115.
 */
export default function CellArrayField({
  value,
  onChange,
  readOnly = false,
  cellKind = 'slot',
  limits,
  payloadOptions,
}: {
  value: CellArray;
  onChange?: (next: CellArray) => void;
  readOnly?: boolean;
  /** `port` = equipment type port array, which also declares direction and offset. */
  cellKind?: 'slot' | 'port';
  /** Per-axis upper bounds below the drawing limit, such as a robot's load slots. */
  limits?: DimLimits;
  /** Payload types a load slot may name; slots show no payload field without it. */
  payloadOptions?: readonly PayloadOption[];
}) {
  const { t } = useTranslation('solution');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const summary = summarizeCellArray(value);
  // The first picked cell represents the selection; edits apply to every picked cell.
  const selected = value.cells.find((c) => c.id === selectedIds[0]) ?? null;
  const many = selectedIds.length > 1;
  /** Whether picked cells disagree on offset; if so the field shows "multiple values". */
  const offsetMixed =
    many && new Set(selectedIds.map((id) => JSON.stringify(value.cells.find((c) => c.id === id)?.contact_offset ?? null))).size > 1;
  /** Applies the same values to every picked cell. */
  const patchSelected = (next: Parameters<typeof updateCell>[2]) =>
    onChange?.(selectedIds.reduce((arr, id) => updateCell(arr, id, next), value));
  const payloadKey = (id: string) => JSON.stringify(value.cells.find((c) => c.id === id)?.payload_ids ?? []);
  const payloadsMixed = many && new Set(selectedIds.map(payloadKey)).size > 1;
  /** Whether every slot already names what the representative slot names. */
  const payloadsUniform = selected !== null && new Set(value.cells.map((c) => payloadKey(c.id))).size === 1;
  const facesMixed = many && new Set(value.cells.filter((c) => selectedIds.includes(c.id)).map(slotFacesText)).size > 1;
  const editable = !readOnly && !!onChange;
  const isPort = cellKind === 'port';
  const isList = value.mode === 'list';
  // Lists move only the column count (port count); rows and levels stay 1.
  const dims: readonly Dim[] = isList ? ['cols'] : DIMS;
  const dimLabel = (dim: Dim) => (isList ? t('cellArray.ports') : t(`cellArray.${dim}`));

  const setDim = (dim: Dim, raw: number) => {
    if (!onChange) return;
    if (isList) {
      onChange(resizeList(value, raw));
      return;
    }
    const next = { rows: value.rows, cols: value.cols, levels: value.levels };
    next[dim] = Math.max(0, Math.min(dimLimit(dim, limits), Math.floor(raw)));
    // Zero applies to all three axes: the server rejects a declaration with no cells.
    if (next[dim] === 0) onChange(resizeCellArray(value, 0, 0, 0));
    else if (value.rows === 0 || value.cols === 0 || value.levels === 0) {
      onChange(resizeCellArray(value, 1, 1, 1));
    } else onChange(resizeCellArray(value, next.rows, next.cols, next.levels));
  };

  return (
    <Stack spacing={1} data-testid="cell-array-field">
      {editable && (
        <Stack direction="row" spacing={1.5} flexWrap="wrap" useFlexGap alignItems="center">
          {isPort && (
            <FormControlLabel
              control={
                <Switch
                  checked={!isList}
                  onChange={(e) => onChange?.(setCellMode(value, e.target.checked ? 'grid' : 'list'))}
                  slotProps={{ input: { role: 'switch', 'aria-label': t('cellArray.cellMode') } }}
                />
              }
              label={t('cellArray.cellMode')}
            />
          )}
          {dims.map((dim) => (
            <Stack
              key={dim}
              direction="row"
              alignItems="center"
              sx={{ border: 1, borderColor: 'divider', borderRadius: 1, overflow: 'hidden' }}
            >
              <IconButton
                aria-label={isList ? t('cellArray.remove.ports') : t(`cellArray.remove.${dim}`)}
                onClick={() => setDim(dim, value[dim] - 1)}
                disabled={value[dim] === 0}
                sx={{ borderRadius: 0 }}
              >
                <Remove fontSize="inherit" />
              </IconButton>
              <TextField
                variant="standard"
                value={value[dim]}
                onChange={(e) => {
                  const n = Number(e.target.value);
                  if (Number.isInteger(n)) setDim(dim, n);
                }}
                slotProps={{
                  input: { disableUnderline: true },
                  htmlInput: {
                    inputMode: 'numeric',
                    'aria-label': dimLabel(dim),
                    'data-testid': `cell-array-${isList ? 'ports' : dim}`,
                    sx: { width: 30, textAlign: 'center', fontWeight: 600, py: 0.25 },
                  },
                }}
              />
              <Typography variant="caption" color="text.secondary" sx={{ px: 0.75 }}>
                {dimLabel(dim)}
              </Typography>
              <IconButton
                aria-label={isList ? t('cellArray.add.ports') : t(`cellArray.add.${dim}`)}
                onClick={() => setDim(dim, value[dim] + 1)}
                disabled={value[dim] >= dimLimit(dim, limits)}
                sx={{ borderRadius: 0 }}
              >
                <Add fontSize="inherit" />
              </IconButton>
            </Stack>
          ))}
        </Stack>
      )}
      {/* Only what the grid cannot show: no cells at all, or how many are disabled. */}
      {(summary.count === 0 || summary.disabled > 0) && (
        <Typography variant="caption" color="text.secondary">
          {summary.count === 0
            ? t('cellArray.none')
            : t('cellArray.disabledCount', { count: summary.disabled })}
        </Typography>
      )}
      {summary.count > 0 && (
        <PortLayout
          geometry={value}
          selectedIds={selectedIds}
          onSelectionChange={setSelectedIds}
          showHelp={editable}
          showDirection={isPort}
          testId="cell-array-layout"
        />
      )}
      {selected && (
        <Stack spacing={1} data-testid="cell-array-selected">
          <Stack direction="row" spacing={1.5} alignItems="center" flexWrap="wrap" useFlexGap>
            <Chip
              label={many ? t('cellArray.selectedCount', { count: selectedIds.length }) : selected.id}

            />
            <IconButton aria-label={t('cellArray.deselect')} onClick={() => setSelectedIds([])}>
              <Close fontSize="inherit" />
            </IconButton>
            {/* Labels differ per cell and are not bulk-editable, so the row hides while several cells are picked. */}
            {!many && (
              <TextField
                label={t('cellArray.label')}
                value={selected.label ?? ''}
                onChange={(e) => patchSelected({ label: e.target.value || null })}
                disabled={!editable}
                sx={{ minWidth: 200 }}
              />
            )}
            <FormControlLabel
              control={
                <Switch
                  checked={selected.enabled}
                  onChange={(e) => patchSelected({ enabled: e.target.checked })}
                  disabled={!editable}
                />
              }
              label={selected.enabled ? t('cellArray.enabled') : t('cellArray.disabledText')}
            />
          </Stack>
          {/* Second row for port cells (direction, offset) so a narrow form does not tangle six fields. */}
          {isPort && (
            <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
              <PortDirectionField
                value={selected.direction}
                onChange={(next) => patchSelected({ direction: next })}
                disabled={!editable}
              />
              <PortOffsetField
                value={selected.contact_offset}
                mixed={offsetMixed}
                onChange={(next) => patchSelected({ contact_offset: next })}
                disabled={!editable}
              />
              <FormControlLabel
                sx={{ mr: 0 }}
                control={
                  <Switch
                    checked={selected.senses_payload === true}
                    onChange={(e) => patchSelected({ senses_payload: e.target.checked })}
                    disabled={!editable}
                    slotProps={{ input: { role: 'switch', 'aria-label': t('port.sensesPayload') } }}
                  />
                }
                label={t('port.sensesPayload')}
              />
            </Stack>
          )}
          {!isPort && payloadOptions && (
            <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
              <SlotPayloadField
                value={selected.payload_ids ?? []}
                options={payloadOptions}
                mixed={payloadsMixed}
                readOnly={!editable}
                onChange={(next) => patchSelected({ payload_ids: next })}
              />
              {editable && value.cells.length > 1 && (
                <Button
                  size="small"
                  disabled={payloadsMixed || payloadsUniform}
                  onClick={() => onChange?.(setAllPayloads(value, selected.payload_ids ?? []))}
                >
                  {t('cellArray.sameForAll')}
                </Button>
              )}
            </Stack>
          )}
          {!isPort && (
            <SlotPlaceFields
              slot={selected}
              many={many}
              facesMixed={facesMixed}
              readOnly={!editable}
              onChange={patchSelected}
            />
          )}
        </Stack>
      )}
    </Stack>
  );
}
