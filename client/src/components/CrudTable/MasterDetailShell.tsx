import { useState, type ReactNode } from 'react';
import { Box, Button, Chip, Divider, Stack, Tab, Tabs, Tooltip, Typography } from '@mui/material';
import { Edit as EditIcon } from '../icons';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
import AdvancedToggle from './AdvancedToggle';
import CountChip from '../CountChip';
import HintLabel from '../master/HintLabel';

/**
 * Field labels inside grid cells and the header editor are hidden **visually only**: the cell label
 * already stands above, and two would read as overlap. The accessible name stays (screen readers,
 * `getByLabel`).
 */
const HIDE_FIELD_LABEL = {
  '& .MuiFormControl-root > .MuiInputLabel-root': {
    position: 'absolute',
    width: 1,
    height: 1,
    overflow: 'hidden',
    clip: 'rect(0 0 0 0)',
    whiteSpace: 'nowrap',
    m: 0,
  },
} as const;

/** One detail property cell: a label/value pair. */
export interface DetailAttribute {
  label: string;
  /** What the property means, on hover over its label. A hint on the editor's own label would never show: that label is hidden here. */
  hint?: ReactNode;
  /** An empty value keeps its slot with `—`; a vanished cell would misalign rows against other models. */
  value: ReactNode;
  /**
   * The screen has this cell but the server contract does not carry it yet (rule 30: only for a
   * contract that is really coming). The label gets a decorative `*`, the value reads "contract
   * pending" in words for screen readers, and one legend line explains the mark; `value` is ignored.
   */
  pending?: boolean;
  /**
   * Input shown in this cell while editing (properties are edited inside the card). When given it
   * replaces `value`; label and position stay, so the grid does not move between reading and editing.
   */
  editor?: ReactNode;
  /**
   * An engineering fact a reader rarely needs at a glance (margins, tolerances, timestamps). Such
   * cells move under one folded "more properties" row after the others, so the first screen keeps
   * the few facts that tell items apart. Editing unfolds them: every editable cell stays reachable.
   */
  advanced?: boolean;
  /** A value said in a sentence: its cell takes the whole row and wraps, where the others are cut to a line. */
  wide?: boolean;
}

export interface MasterDetailShellProps {
  /** Display name of the selected row, as the shell header. */
  title: string;
  /** Chips or badges next to the title (state, code and the like). */
  titleAdornment?: ReactNode;
  /** One-line summary under the title. */
  subtitle?: ReactNode;
  /**
   * Inputs shown in place of title and subtitle while editing (name, description). The right side
   * of the header (chips, buttons) stays.
   */
  headerEditor?: ReactNode;
  /** Header edit action; the button is hidden when not given (the caller decides RBAC). */
  onEdit?: () => void;
  /**
   * Why the row cannot be edited in its current state. No permission hides the button; a state
   * lock shows it disabled with this reason as a tooltip. When given, a locked "Edit" button shows
   * even without `onEdit`.
   */
  editLocked?: string;
  /**
   * Row actions **left of** the edit button (change password, lock and the like). Edit is always
   * rightmost: the same button in the same place across screens is what hands learn.
   */
  actions?: ReactNode;
  /**
   * Full-width band right under the header: why this item is in its current state (for example an
   * inactive organization).
   */
  notice?: ReactNode;
  /** Three-column property grid. */
  attributes?: DetailAttribute[];
  /**
   * Minimum property cell width (px). When given the grid fits the column count to the **card
   * width** (`auto-fit`). The default three columns follow the viewport, so they stay three even
   * in the narrow middle column (280) of a three-column layout. At least **two** columns are kept
   * however narrow: a single column would push the list below off screen.
   */
  attributeMinWidth?: number;
  /** Free slot under the properties (for example a capability chip row). */
  extra?: ReactNode;
  /**
   * Tab row under the header. The header stays whichever tab is open; the caller swaps the property
   * grid and body per tab. No tab row when omitted.
   *
   * `placement: 'body'` puts the row under the property grid and extra slot instead, for tabs that
   * switch only the sections below an item's properties (its instances, its drive limits): the
   * properties stay in view on every tab.
   */
  tabs?: {
    value: string;
    onChange: (key: string) => void;
    items: { key: string; label: string; count?: number }[];
    placement?: 'header' | 'body';
    /** End of the tab row, for the open tab's own action (its list's add button). */
    trailing?: ReactNode;
  };
  /**
   * Editing: an "Editing" chip shows next to the title and the header edit button hides (editing
   * ends through the save bar in `footer`, `EditToggleBar`). Outside editing the card is read-only.
   */
  editing?: boolean;
  /** Body: the instance sub-list panel or a substitute notice. A card of attributes alone has none. */
  children?: ReactNode;
  /** Fixed slot under the body, outside the scroll so it always shows (where the save bar goes). */
  footer?: ReactNode;
}

/**
 * Master-detail **detail card**: header (name, state, edit), property grid, sub-list.
 *
 * Properties go in a grid rather than sentences because the same item in the same place lets a
 * reader flipping between models **swap only the values**. Sentences must be read from the start
 * every time.
 */
export default function MasterDetailShell({
  title,
  titleAdornment,
  subtitle,
  headerEditor,
  onEdit,
  editLocked,
  actions,
  notice,
  attributes,
  attributeMinWidth,
  extra,
  tabs,
  editing,
  children,
  footer,
}: MasterDetailShellProps) {
  const { t } = useTranslation('common');
  // Kept across item switches: a reader comparing models keeps the fold the way they left it.
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const primaryCells = attributes?.filter((attr) => !attr.advanced) ?? [];
  const advancedCells = attributes?.filter((attr) => attr.advanced) ?? [];
  const showAdvanced = advancedOpen || Boolean(editing);
  const gridSx = {
    display: 'grid',
    gridTemplateColumns: attributeMinWidth
      ? `repeat(auto-fit, minmax(min(${attributeMinWidth}px, calc(50% - 10px)), 1fr))`
      : { xs: 'repeat(2, 1fr)', sm: 'repeat(3, 1fr)' },
    gap: '16px 20px',
    px: 2.5,
  } as const;
  const cell = (attr: DetailAttribute) => (
    <Box key={attr.label} sx={{ minWidth: 0, gridColumn: attr.wide ? '1 / -1' : undefined }}>
      <Typography
        sx={{
          fontSize: fs.tableHead,
          fontWeight: 600,
          color: 'probe.textFaint',
          // No uppercase transform: labels carry units such as "Dimensions (mm)".
          letterSpacing: '.03em',
          mb: 0.5,
        }}
      >
        {attr.hint ? <HintLabel label={attr.label} hint={attr.hint} /> : attr.label}
        {attr.pending && (
          // Decoration only: kept out of the accessible name so label lookups still match.
          <Box component="span" aria-hidden sx={{ ml: 0.4, color: 'warning.main' }}>
            *
          </Box>
        )}
      </Typography>
      {attr.pending ? (
        <Typography
          noWrap
          data-attr-pending
          sx={{ fontSize: fs.bodyStrong, fontStyle: 'italic', color: 'probe.textFaint' }}
        >
          {t('pendingContract.value')}
        </Typography>
      ) : attr.editor ? (
        <Box sx={HIDE_FIELD_LABEL}>{attr.editor}</Box>
      ) : (
        // A div, because the value may be a chip row (Stack); a <div> inside <p> warns.
        <Typography component="div" noWrap={!attr.wide} sx={{ fontSize: fs.bodyStrong, fontWeight: 500 }}>
          {attr.value || '—'}
        </Typography>
      )}
    </Box>
  );
  const inBody = tabs?.placement === 'body';
  const hasBody = children !== undefined && children !== null && children !== false;
  const tabRow = tabs && (
    // The tab row doubles as the underline of what stands above it (a single border-bottom).
    <Stack
      direction="row"
      alignItems="center"
      spacing={1}
      sx={{ px: 1.25, borderBottom: 1, borderColor: 'divider', flex: 'none' }}
    >
      <Tabs
        value={tabs.value}
        onChange={(_, value: string) => tabs.onChange(value)}
        sx={{ minHeight: 40, flex: 1, minWidth: 0 }}
      >
        {tabs.items.map((item) => (
          <Tab
            key={item.key}
            value={item.key}
            data-testid={`detail-tab-${item.key}`}
            sx={{ minHeight: 40, py: 0, fontSize: fs.label, fontWeight: 700 }}
            label={
              <Stack direction="row" spacing={0.75} alignItems="center">
                <span>{item.label}</span>
                {item.count !== undefined && (
                  <CountChip count={item.count} />
                )}
              </Stack>
            }
          />
        ))}
      </Tabs>
      {/* Its right edge lines up with the body's and with the header's edit button. */}
      {tabs.trailing && <Box sx={{ display: 'flex', flex: 'none', pr: 1.25 }}>{tabs.trailing}</Box>}
    </Stack>
  );
  return (
    <Stack sx={{ height: '100%', minHeight: 0 }}>
      <Stack
        direction="row"
        alignItems="flex-start"
        justifyContent="space-between"
        spacing={2}
        sx={{ px: 2.5, pt: 2.25, pb: 2, flex: 'none' }}
      >
        <Box sx={{ minWidth: 0, flex: headerEditor ? 1 : undefined }}>
          {/* On a narrow card the chips wrap under the title, so the title does not compete with them for width. */}
          <Stack direction="row" alignItems="center" useFlexGap sx={{ flexWrap: 'wrap', columnGap: 1.25, rowGap: 0.5 }}>
            {headerEditor ? (
              <Box sx={{ flex: 1, minWidth: 0, ...HIDE_FIELD_LABEL }}>{headerEditor}</Box>
            ) : (
              // A real heading element (h2). A styled <p> only looks big: in the accessibility tree it is a body
              // paragraph, invisible to screen reader heading navigation and to code that finds rows by heading.
              <Typography variant="h5" component="h2" noWrap sx={{ maxWidth: '100%' }}>
                {title}
              </Typography>
            )}
            {titleAdornment}
            {editing && (
              <Chip
                color="warning"
                variant="outlined"
                label={t('detail.editing')}
                data-testid="detail-editing"
                sx={{ height: 22, fontSize: fs.tag, fontWeight: 700 }}
              />
            )}
          </Stack>
          {subtitle && !headerEditor && (
            <Typography sx={{ fontSize: fs.body, color: 'text.secondary', mt: 0.6 }}>
              {subtitle}
            </Typography>
          )}
        </Box>
        {(actions || onEdit || editLocked) && !editing && (
          <Stack direction="row" spacing={1} alignItems="center" sx={{ flex: 'none' }}>
            {actions}
            {onEdit ? (
              <Button variant="outlined" color="inherit" startIcon={<EditIcon />} onClick={onEdit} data-testid="detail-edit">
                {t('action.edit')}
              </Button>
            ) : editLocked ? (
              // A disabled button fires no events, so the wrapping span carries the reason tooltip.
              <Tooltip title={editLocked}>
                <Box component="span" data-testid="detail-edit-locked">
                  <Button variant="outlined" color="inherit" startIcon={<EditIcon />} disabled>
                    {t('action.edit')}
                  </Button>
                </Box>
              </Tooltip>
            ) : null}
          </Stack>
        )}
      </Stack>
      {tabRow && !inBody ? tabRow : <Divider />}
      {notice}
      {/*
       * Grid, extra slot and body share one scroll, so however long the editor grows the save bar
       * (footer) outside it stays visible. While editing, `probe-form` lays switch rows out like the
       * dialogs (label left, switch right).
       */}
      <Box className={editing ? 'probe-form' : undefined} sx={{ flex: 1, minHeight: 0, overflowY: 'auto' }}>
        {attributes && attributes.length > 0 && (
          <>
            {primaryCells.length > 0 && (
              <Box sx={{ ...gridSx, pt: 2.25, pb: advancedCells.length > 0 ? 1 : 2.25 }}>{primaryCells.map(cell)}</Box>
            )}
            {advancedCells.length > 0 && (
              <>
                {!editing && (
                  <Box sx={{ px: 1.75, pb: showAdvanced ? 1 : 1.5, pt: primaryCells.length > 0 ? 0 : 1.5 }}>
                    <AdvancedToggle
                      open={showAdvanced}
                      count={advancedCells.length}
                      onToggle={() => setAdvancedOpen(!advancedOpen)}
                    />
                  </Box>
                )}
                {showAdvanced && (
                  <Box sx={{ ...gridSx, pt: editing ? 0 : 0.5, pb: 2.25 }} data-testid="detail-advanced">
                    {advancedCells.map(cell)}
                  </Box>
                )}
              </>
            )}
            {attributes.some((attr) => attr.pending) && (
              <Typography sx={{ fontSize: fs.caption, color: 'probe.textFaint', px: 2.5, pb: 1.75, mt: -1 }}>
                {t('pendingContract.legend')}
              </Typography>
            )}
            {(inBody ? Boolean(extra) : Boolean(extra) || hasBody) && <Divider />}
          </>
        )}
        {extra && <Box sx={{ px: 2.5, pt: 1.75, pb: inBody ? 1.75 : 0 }}>{extra}</Box>}
        {inBody && tabRow}
        {hasBody && <Box sx={{ px: 2.5, pt: 1.75, pb: 2.5 }}>{children}</Box>}
      </Box>
      {footer}
    </Stack>
  );
}
