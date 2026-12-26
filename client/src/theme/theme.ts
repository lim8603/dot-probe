import { alpha, createTheme, type Theme } from '@mui/material/styles';
import type { PaletteMode } from '@mui/material';
import { koKR, enUS, zhCN, type Localization } from '@mui/material/locale';
import {
  koKR as gridKoKR,
  enUS as gridEnUS,
  zhCN as gridZhCN,
} from '@mui/x-data-grid/locales';
// Registers MuiDataGrid in the MUI theme `components` type (module augmentation).
import type {} from '@mui/x-data-grid/themeAugmentation';
import type { SupportedLanguage } from '../i18n';
import { color, fontFamily, px, radius, shadow, size, spacing, typeStyle, type ThemeId } from './tokens';

/**
 * Probe MUI theme: the density and scale layer that brings `design/design-system/tokens.json` (via
 * `tokens.ts`) into MUI. The mockups read as 13px body text, 30-34px controls, 22px chips, 11.5px table
 * headers and panels drawn as paper plus a 1px border with no shadow.
 * Screens do not set `size` or `fontSize` by hand; the defaults come from here.
 */

/** Monospace is for machine-read values only (signals, bit names, JSON, hashes, addresses). */
export const MONO_FONT = fontFamily.mono;

declare module '@mui/material/styles' {
  /** Design-system colours that have no MUI palette slot. */
  interface ProbePalette {
    textFaint: string;
    borderSoft: string;
    bgSubtle: string;
    bgNav: string;
    bgHover: string;
    bgSelected: string;
    chipBg: string;
    chipText: string;
    fillSuccess: string;
    fillWarning: string;
    fillNeutral: string;
    textOnNeutral: string;
    textOnSuccess: string;
    warningText: string;
    successText: string;
    errorText: string;
    errorBg: string;
    errorBorder: string;
    successBorder: string;
    primaryOutline: string;
    scrim: string;
    modeManual: string;
    modeMaintenance: string;
    zoneWait: string;
    mapCanvas: string;
    mapPlaceholder: string;
    mapPayload: string;
    drawingCanvas: string;
    drawingStructure: string;
    drawingLine: string;
    drawingExcluded: string;
    drawingGhost: string;
  }
  interface Palette {
    probe: ProbePalette;
  }
  interface PaletteOptions {
    probe?: ProbePalette;
  }
  interface TypographyVariants {
    help: React.CSSProperties;
    kpi: React.CSSProperties;
    tag: React.CSSProperties;
    badge: React.CSSProperties;
    micro: React.CSSProperties;
    code: React.CSSProperties;
  }
  interface TypographyVariantsOptions {
    help?: React.CSSProperties;
    kpi?: React.CSSProperties;
    tag?: React.CSSProperties;
    badge?: React.CSSProperties;
    micro?: React.CSSProperties;
    code?: React.CSSProperties;
  }
}

declare module '@mui/material/Typography' {
  interface TypographyPropsVariantOverrides {
    help: true;
    kpi: true;
    tag: true;
    badge: true;
    micro: true;
    code: true;
  }
}

/** Text unit adornment (`withUnit`, `SchemaFields`); marked with a class because `:has` selectors cannot nest. */
const UNIT_ADORNMENT = '.probe-unit';
const REQUIRED_TAG: Record<SupportedLanguage, string> = { ko: '필수', en: 'Required', zh: '必填' };

const MUI_LOCALES: Record<SupportedLanguage, Localization> = { ko: koKR, en: enUS, zh: zhCN };
const GRID_LOCALES: Record<SupportedLanguage, typeof gridKoKR> = { ko: gridKoKR, en: gridEnUS, zh: gridZhCN };

const R = {
  xs: px(radius['radius-xs']),
  sm: px(radius['radius-sm']),
  md: px(radius['radius-md']),
  lg: px(radius['radius-lg']),
  xl: px(radius['radius-xl']),
  pill: px(radius['radius-pill']),
};
const SP = {
  '0.5': px(spacing['space-0.5']),
  '1.5': px(spacing['space-1.5']),
  '2': px(spacing['space-2']),
  '2.5': px(spacing['space-2.5']),
  '3': px(spacing['space-3']),
  '4': px(spacing['space-4']),
  '5': px(spacing['space-5']),
};
const SZ = {
  controlSm: px(size['control-height-sm']),
  control: px(size['control-height']),
  menuItem: px(size['menu-item-height']),
  chip: px(size['chip-height']),
  tag: px(size['tag-height']),
  selectBar: px(size['row-select-bar']),
};

/** Maps a text style token to an MUI typography variant fragment (px numbers). */
function type(name: keyof typeof typeStyle) {
  const t = typeStyle[name];
  return {
    fontSize: px(t.fontSize),
    fontWeight: t.fontWeight,
    ...('lineHeight' in t ? { lineHeight: t.lineHeight } : {}),
    ...('letterSpacing' in t ? { letterSpacing: t.letterSpacing } : {}),
  };
}

function palette(mode: ThemeId) {
  const c = (name: keyof typeof color) => color[name][mode];
  return {
    mode,
    // How far MUI darkens `main` for the hover fill of a colour that names no `dark` (error, success). Dark
    // mode writes dark words on light fills, where MUI's own 0.3 leaves red at 2.95:1.
    ...(mode === 'dark' ? { tonalOffset: { light: 0.2, dark: 0.08 } } : {}),
    primary: {
      main: c('primary'),
      light: c('primary-light'),
      dark: c('primary-dark'),
      contrastText: c('text-on-primary'),
    },
    secondary: { main: c('secondary') },
    error: { main: c('error'), contrastText: c('text-on-error') },
    // `dark` is the text token, not MUI's derived shade: screens write warning words in `warning.dark`,
    // and the derived light shade (#C46300) is 4.1:1 on white.
    warning: { main: c('warning'), dark: c('warning-text'), contrastText: c('text-on-warning') },
    // Dark-mode success green is light (#66BB6A), so text on it is dark. Chip fills (`fill-success`) stay dark
    // green with white text in both themes.
    success: { main: c('success'), contrastText: mode === 'dark' ? '#121212' : c('text-on-success') },
    info: { main: c('info'), contrastText: c('text-on-primary') },
    background: { default: c('bg-default'), paper: c('bg-paper') },
    text: { primary: c('text-primary'), secondary: c('text-secondary'), disabled: c('action-disabled') },
    divider: c('border'),
    action: {
      hover: c('bg-hover'),
      selected: c('bg-selected'),
      disabled: c('action-disabled'),
      disabledBackground: c('action-disabled-bg'),
    },
    probe: {
      textFaint: c('text-faint'),
      borderSoft: c('border-soft'),
      bgSubtle: c('bg-subtle'),
      bgNav: c('bg-nav'),
      bgHover: c('bg-hover'),
      bgSelected: c('bg-selected'),
      chipBg: c('chip-bg'),
      chipText: c('chip-text'),
      fillSuccess: c('fill-success'),
      fillWarning: c('fill-warning'),
      fillNeutral: c('fill-neutral'),
      textOnNeutral: c('text-on-neutral'),
      textOnSuccess: c('text-on-success'),
      warningText: c('warning-text'),
      successText: c('success-text'),
      errorText: c('error-text'),
      errorBg: c('error-bg'),
      errorBorder: c('error-border'),
      successBorder: c('success-border'),
      primaryOutline: c('primary-outline'),
      scrim: c('scrim'),
      modeManual: c('mode-manual'),
      modeMaintenance: c('mode-maintenance'),
      zoneWait: c('zone-wait'),
      mapCanvas: c('map-canvas'),
      mapPlaceholder: c('map-placeholder'),
      mapPayload: c('map-payload'),
      drawingCanvas: c('drawing-canvas'),
      drawingStructure: c('drawing-structure'),
      drawingLine: c('drawing-line'),
      drawingExcluded: c('drawing-excluded'),
      drawingGhost: c('drawing-ghost'),
    },
  };
}

/** Typography scale: tokens mapped onto MUI variant names (h5 = page-title, h6 = panel-title, body1 = body). */
function typography() {
  return {
    fontFamily: fontFamily.sans,
    fontSize: 13,
    h1: { fontSize: 22, fontWeight: 600, lineHeight: 1.3 },
    h2: { fontSize: 20, fontWeight: 600, lineHeight: 1.3 },
    h3: { fontSize: 18, fontWeight: 600, lineHeight: 1.3 },
    h4: { fontSize: 17, fontWeight: 600, lineHeight: 1.3 },
    h5: { ...type('page-title'), lineHeight: 1.35 },
    h6: { ...type('panel-title'), lineHeight: 1.35 },
    subtitle1: { ...type('body-strong'), lineHeight: 1.5 },
    subtitle2: { ...type('label'), lineHeight: 1.5 },
    body1: type('body'),
    body2: { fontSize: px(typeStyle.label.fontSize), fontWeight: 400, lineHeight: 1.5 },
    caption: type('caption'),
    overline: { ...type('table-head'), lineHeight: 1.5, textTransform: 'uppercase' as const },
    button: { ...type('button'), lineHeight: 1.4, textTransform: 'none' as const },
    help: type('help'),
    kpi: { ...type('kpi-value'), fontVariantNumeric: 'tabular-nums' },
    tag: { ...type('tag'), lineHeight: 1.4 },
    badge: { ...type('badge'), lineHeight: 1.4 },
    micro: { ...type('micro'), lineHeight: 1.4, textTransform: 'uppercase' as const },
    code: { ...type('code'), fontFamily: MONO_FONT, lineHeight: 1.5 },
  };
}

/** Control dimensions for inputs, buttons, chips and menus. */
function controls(lang: SupportedLanguage): Theme['components'] {
  return {
    MuiButton: {
      defaultProps: { size: 'small', disableElevation: true },
      styleOverrides: {
        root: { padding: '6px 13px', minWidth: 0, borderRadius: R.sm, whiteSpace: 'nowrap' },
        sizeSmall: { padding: '6px 13px', fontSize: px(typeStyle.button.fontSize) },
        sizeMedium: { padding: '7px 16px' },
        startIcon: { marginRight: SP['1.5'] },
        endIcon: { marginLeft: SP['1.5'] },
      },
      // Grey outline = secondary action ("Edit", "Cancel", "Replace"), always `variant="outlined" color="inherit"`.
      variants: [
        {
          props: { variant: 'outlined', color: 'inherit' },
          style: ({ theme }) => ({
            color: theme.palette.text.secondary,
            borderColor: theme.palette.divider,
            fontSize: px(typeStyle.label.fontSize),
            padding: '6px 14px',
            '&:hover': { borderColor: theme.palette.text.secondary, backgroundColor: theme.palette.action.hover },
          }),
        },
      ],
    },
    MuiIconButton: {
      defaultProps: { size: 'small' },
      styleOverrides: {
        sizeSmall: { padding: SP['0.5'], borderRadius: R.md, '& .MuiSvgIcon-root': { fontSize: 20 } },
      },
    },
    MuiToggleButtonGroup: { defaultProps: { size: 'small' } },
    MuiToggleButton: {
      styleOverrides: {
        root: ({ theme }) => ({
          textTransform: 'none',
          fontSize: px(typeStyle.label.fontSize),
          fontWeight: 600,
          padding: '5px 10px',
          // A selected segment looks like a selected filter chip: light primary background with primary text.
          '&.Mui-selected, &.Mui-selected:hover': {
            backgroundColor: theme.palette.probe.bgSelected,
            color: theme.palette.primary.main,
          },
        }),
      },
    },
    MuiTextField: { defaultProps: { size: 'small' } },
    MuiFormControl: { defaultProps: { size: 'small' } },
    MuiAutocomplete: {
      defaultProps: { size: 'small' },
      styleOverrides: {
        inputRoot: { '&.MuiInputBase-sizeSmall': { paddingTop: 4, paddingBottom: 4 } },
        paper: ({ theme }) => ({ borderRadius: R.md, boxShadow: shadow['shadow-popover'], border: `1px solid ${theme.palette.divider}` }),
        option: { minHeight: SZ.menuItem, fontSize: px(typeStyle.label.fontSize) },
      },
    },
    MuiInputBase: {
      styleOverrides: {
        root: { fontSize: px(typeStyle.body.fontSize) },
        // Placeholders stay clearly lighter than values; at the default opacity they read as values in dark mode.
        input: ({ theme }) => ({ height: '1.5em', '&::placeholder': { color: theme.palette.text.disabled, opacity: 1 } }),
      },
    },
    MuiOutlinedInput: {
      // Labels sit above the field, so the outline keeps no label notch.
      defaultProps: { notched: false },
      styleOverrides: {
        root: ({ theme }) => ({
          borderRadius: R.sm,
          backgroundColor: theme.palette.background.paper,
          // Text units (kg, mm, min) are a grey cell on the right and the value is right-aligned (mockup `unitTag`).
          [`&:has(> ${UNIT_ADORNMENT})`]: { paddingRight: 0, '& input': { textAlign: 'right' } },
        }),
        // 34px = 7.5 + 19 (1.5em of 13px) + 7.5, the form input and select height (`control-height`).
        inputSizeSmall: { padding: '7.5px 10px', height: (SZ.control - 15) / 1 },
        multiline: { padding: 0 },
        // With the legend hidden, the fieldset still sits at top -5px and the border floats 5px above the input.
        notchedOutline: ({ theme }) => ({ top: 0, borderColor: theme.palette.divider, '& legend': { display: 'none' } }),
      },
    },
    MuiInputAdornment: {
      styleOverrides: {
        positionEnd: ({ theme }) => ({
          [`&${UNIT_ADORNMENT}`]: {
            alignSelf: 'stretch',
            height: 'auto',
            maxHeight: 'none',
            margin: `0 0 0 ${SP['2']}px`,
            padding: '0 10px',
            borderLeft: `1px solid ${theme.palette.divider}`,
            borderRadius: `0 ${R.sm}px ${R.sm}px 0`,
            backgroundColor: theme.palette.probe.bgSubtle,
            '& .MuiTypography-root': { ...type('label'), fontWeight: 600, color: theme.palette.text.secondary },
          },
        }),
      },
    },
    MuiInputLabel: {
      // Labels sit above the field (12.5 / 600, mockup `dlgLabel`); floating labels were clipped in the first
      // field and made the spacing uneven between fields.
      defaultProps: { shrink: true },
      styleOverrides: {
        root: ({ theme }) => ({
          ...type('label'),
          fontWeight: 600,
          color: theme.palette.text.secondary,
          position: 'relative',
          transform: 'none',
          marginBottom: SP['1.5'],
          maxWidth: '100%',
          '&.Mui-focused': { color: theme.palette.text.secondary },
          '&.Mui-error': { color: theme.palette.error.main },
        }),
      },
    },
    MuiFormHelperText: {
      styleOverrides: {
        root: ({ theme }) => ({ ...type('help'), color: theme.palette.probe.textFaint, margin: `${SP['0.5']}px 0 0` }),
      },
    },
    MuiFormLabel: {
      styleOverrides: {
        root: ({ theme }) => ({
          fontSize: px(typeStyle.body.fontSize),
          // Required fields get a text tag instead of an asterisk (mockup `reqMark`).
          '&.Mui-required::after': {
            // Empty alt text: the tag is visual only and stays out of the accessible name.
            content: `"${REQUIRED_TAG[lang]}" / ""`,
            marginLeft: SP['1.5'],
            padding: '0 4px',
            fontSize: 10,
            fontWeight: 700,
            lineHeight: 1.5,
            color: theme.palette.primary.main,
            border: `1px solid ${theme.palette.primary.main}`,
            borderRadius: R.xs,
          },
        }),
        asterisk: { display: 'none' },
      },
    },
    MuiFormControlLabel: {
      styleOverrides: {
        root: {
          // Switch rows inside a form put the label left and the switch right (mockup `switchRow`), in dialogs and
          // in cards being edited (`probe-form`).
          '.MuiDialogContent-root &:has(.MuiSwitch-root), .probe-form &:has(.MuiSwitch-root)': {
            flexDirection: 'row-reverse',
            justifyContent: 'space-between',
            width: '100%',
            marginLeft: 0,
            marginRight: 0,
          },
        },
        label: { fontSize: px(typeStyle.body.fontSize) },
      },
    },
    MuiCheckbox: { defaultProps: { size: 'small' } },
    MuiRadio: { defaultProps: { size: 'small' } },
    MuiSwitch: { defaultProps: { size: 'small' } },
    MuiSelect: { styleOverrides: { icon: { right: 6 } } },
    MuiMenuItem: {
      styleOverrides: {
        root: {
          minHeight: SZ.menuItem,
          fontSize: px(typeStyle.label.fontSize),
          fontWeight: 500,
          padding: '6px 12px',
          '&.Mui-selected': { fontWeight: 600 },
        },
      },
    },
    MuiChip: {
      defaultProps: { size: 'small' },
      styleOverrides: {
        root: ({ theme }) => ({
          fontWeight: typeStyle.chip.fontWeight,
          // Neutral tags (capabilities, kinds) use `chip-bg` / `chip-text`; status chips take their fill from the
          // colour prop.
          '&.MuiChip-filledDefault': { backgroundColor: theme.palette.probe.chipBg, color: theme.palette.probe.chipText },
          '&.MuiChip-filledSuccess': { backgroundColor: theme.palette.probe.fillSuccess, color: theme.palette.probe.textOnSuccess },
          '&.MuiChip-filledWarning': { backgroundColor: theme.palette.probe.fillWarning, color: theme.palette.warning.contrastText },
          // Selected filter chips and count badges: light primary background with a primary outline, not a fill.
          // Dark primary text on that background reaches only 4:1, so the label takes the body text there.
          '&.MuiChip-outlinedPrimary': {
            backgroundColor: theme.palette.probe.bgSelected,
            ...(theme.palette.mode === 'dark' ? { color: theme.palette.text.primary } : {}),
          },
          // Full-strength orange text is 2.7:1 on white; the outline keeps the orange.
          '&.MuiChip-outlinedWarning': { color: theme.palette.probe.warningText },
        }),
        sizeSmall: { height: SZ.chip, fontSize: px(typeStyle.chip.fontSize), borderRadius: R.pill },
        labelSmall: { paddingLeft: 9, paddingRight: 9 },
        iconSmall: { fontSize: 14, marginLeft: 6, marginRight: -4 },
        deleteIconSmall: { fontSize: 14, marginRight: 4 },
      },
    },
    MuiBadge: {
      styleOverrides: {
        badge: { ...type('badge'), height: 18, minWidth: 18, padding: '0 5px', borderRadius: 9 },
      },
    },
    MuiPagination: { defaultProps: { size: 'small' } },
    MuiTooltip: {
      // Tooltips carry only reasons and explanations. Non-interactive tooltips close when the pointer moves
      // onto them, so they never cover a menu that opens below.
      defaultProps: { disableInteractive: true },
      styleOverrides: { tooltip: { fontSize: px(typeStyle.help.fontSize), padding: '5px 8px', borderRadius: R.sm } },
    },
  };
}

/**
 * Surfaces, tables and dialogs: panels are paper plus a 1px border; only floating surfaces (dialogs,
 * menus, drawers) cast a shadow.
 */
// DataGrid `styleOverrides` callbacks receive a `BaseTheme`; a palette-only helper accepts both.
type Themed = Pick<Theme, 'palette'>;
function surfaces(): Theme['components'] {
  const head = (theme: Themed) => ({
    ...type('table-head'),
    color: theme.palette.probe.textFaint,
    backgroundColor: theme.palette.probe.bgSubtle,
  });
  const selectedRow = (theme: Themed) => ({
    backgroundColor: theme.palette.probe.bgSelected,
    boxShadow: `inset ${SZ.selectBar}px 0 0 ${theme.palette.primary.main}`,
  });
  return {
    MuiCssBaseline: {
      styleOverrides: (theme) => ({
        // Korean wraps between words, not inside one; a word longer than its line (a serial, an
        // address) still breaks rather than overflow. Chinese has no spaces, so it keeps the default.
        'body:lang(ko)': { wordBreak: 'keep-all', overflowWrap: 'break-word' },
        // Chrome paints autofilled inputs with its own blue; repaint with the paper colour so the outlined
        // label stays legible (it appears with saved credentials).
        'input:-webkit-autofill, input:-webkit-autofill:hover, input:-webkit-autofill:focus, input:-webkit-autofill:active':
          {
            WebkitBoxShadow: `0 0 0 100px ${theme.palette.background.paper} inset`,
            WebkitTextFillColor: theme.palette.text.primary,
            caretColor: theme.palette.text.primary,
            transition: 'background-color 9999s ease-out 0s',
          },
      }),
    },
    MuiPaper: {
      styleOverrides: {
        root: { backgroundImage: 'none' },
        rounded: { borderRadius: R.lg },
        elevation1: ({ theme }) => ({ boxShadow: 'none', border: `1px solid ${theme.palette.divider}` }),
      },
    },
    MuiCard: { defaultProps: { variant: 'outlined' } },
    MuiCardHeader: {
      styleOverrides: {
        root: { padding: '14px 16px' },
        title: type('panel-title'),
        subheader: ({ theme }) => ({ ...type('caption'), color: theme.palette.text.secondary }),
      },
    },
    MuiCardContent: { styleOverrides: { root: { padding: SP['4'], '&:last-child': { paddingBottom: SP['4'] } } } },
    MuiAppBar: {
      defaultProps: { elevation: 0, color: 'default' },
      styleOverrides: {
        root: ({ theme }) => ({ backgroundColor: theme.palette.background.paper, borderBottom: `1px solid ${theme.palette.divider}` }),
      },
    },
    MuiTabs: { styleOverrides: { root: { minHeight: 40 } } },
    MuiTab: {
      styleOverrides: {
        root: { minHeight: 40, minWidth: 0, padding: '10px 12px', ...type('body-strong'), textTransform: 'none' },
      },
    },
    MuiTable: { defaultProps: { size: 'small' } },
    MuiTableCell: {
      styleOverrides: {
        root: ({ theme }) => ({ borderBottomColor: theme.palette.probe.borderSoft, padding: '9px 16px', fontSize: px(typeStyle.body.fontSize) }),
        sizeSmall: { padding: '9px 16px' },
        head: ({ theme }) => ({ ...head(theme), padding: '10px 16px', borderBottomColor: theme.palette.divider }),
      },
    },
    MuiTableRow: { styleOverrides: { root: ({ theme }) => ({ '&.Mui-selected, &.Mui-selected:hover': selectedRow(theme) }) } },
    MuiTablePagination: {
      styleOverrides: {
        root: ({ theme }) => ({ borderTop: `1px solid ${theme.palette.divider}` }),
        toolbar: { minHeight: 40, paddingLeft: SP['4'], paddingRight: SP['2'] },
        selectLabel: { ...type('caption'), margin: 0 },
        displayedRows: { ...type('caption'), margin: 0, fontVariantNumeric: 'tabular-nums' },
        select: { fontSize: px(typeStyle.caption.fontSize) },
      },
    },
    MuiDataGrid: {
      // Every list shares a 44px row height: two-line cells (name plus a secondary line) still fit, and a
      // list shows more rows before it pages. Headers stay at 36.
      defaultProps: { density: 'standard', rowHeight: 44, columnHeaderHeight: 36 },
      styleOverrides: {
        root: ({ theme }) => ({
          fontSize: px(typeStyle.body.fontSize),
          backgroundColor: theme.palette.background.paper,
          '--DataGrid-containerBackground': theme.palette.probe.bgSubtle,
          '--DataGrid-rowBorderColor': theme.palette.probe.borderSoft,
          // Clicking a row left a blue box on one cell, as if half the row were selected; the outline is shown
          // for keyboard focus only.
          '& .MuiDataGrid-cell:focus, & .MuiDataGrid-cell:focus-within, & .MuiDataGrid-columnHeader:focus, & .MuiDataGrid-columnHeader:focus-within':
            { outline: 'none' },
          '& .MuiDataGrid-cell:focus-visible, & .MuiDataGrid-columnHeader:focus-visible': {
            outline: `2px solid ${theme.palette.primary.main}`,
            outlineOffset: -2,
          },
          '& .MuiDataGrid-columnSeparator': { color: 'transparent' },
          // The last column's separator sticks out 5px and gave every list a horizontal scrollbar.
          '& .MuiDataGrid-columnHeader:last-of-type .MuiDataGrid-columnSeparator': { display: 'none' },
          '& .MuiDataGrid-columnHeaders, & .MuiDataGrid-columnHeader': { backgroundColor: theme.palette.probe.bgSubtle },
          '& .MuiDataGrid-columnHeaderTitle': { ...head(theme), backgroundColor: 'transparent' },
          '& .MuiDataGrid-row.Mui-selected, & .MuiDataGrid-row.Mui-selected:hover': selectedRow(theme),
          // Text cells centre on the line height, but blocks from `renderCell` (`Typography` and the like) sit at
          // the top with their own line height. Cells holding elements are flex, vertically centred, and follow
          // the column alignment.
          '& .MuiDataGrid-cell:has(> *)': { display: 'flex', alignItems: 'center' },
          '& .MuiDataGrid-cell:has(> *) > *': { minWidth: 0 },
          '& .MuiDataGrid-cell--textRight:has(> *)': { justifyContent: 'flex-end' },
          '& .MuiDataGrid-cell--textCenter:has(> *)': { justifyContent: 'center' },
          '& .MuiDataGrid-footerContainer': { minHeight: 40, borderTop: `1px solid ${theme.palette.divider}` },
          '& .MuiTablePagination-root': { borderTop: 0 },
          // Row actions stand on the row being worked on: the hovered one, the one holding keyboard focus
          // and the selected one. A column of identical icons down every row read as noise and hid the
          // data. Hidden by opacity only, so nothing moves and keyboard focus still reaches them; a device
          // that cannot hover shows them always.
          '@media (hover: hover)': {
            '& .crud-row-actions': { opacity: 0, transition: 'opacity .12s' },
            '& .MuiDataGrid-row:hover .crud-row-actions, & .MuiDataGrid-row:focus-within .crud-row-actions, & .crud-row--selected .crud-row-actions':
              { opacity: 1 },
          },
        }),
      },
    },
    MuiListItemText: {
      styleOverrides: {
        primary: { fontSize: px(typeStyle['body-strong'].fontSize), fontWeight: 500 },
        secondary: type('help'),
      },
    },
    MuiListItemButton: {
      styleOverrides: {
        root: ({ theme }) => ({ borderRadius: R.md, '&.Mui-selected, &.Mui-selected:hover': selectedRow(theme) }),
      },
    },
    MuiBreadcrumbs: {
      styleOverrides: {
        root: { fontSize: px(typeStyle.body.fontSize) },
        separator: ({ theme }) => ({ color: theme.palette.text.secondary, marginLeft: 6, marginRight: 6 }),
      },
    },
    MuiDialog: {
      styleOverrides: {
        root: ({ theme }) => ({ '& .MuiBackdrop-root': { backgroundColor: theme.palette.probe.scrim } }),
        paper: { borderRadius: R.xl, boxShadow: shadow['shadow-dialog'] },
        // Add dialogs are 440 wide, form dialogs 560.
        paperWidthXs: { maxWidth: 440 },
        paperWidthSm: { maxWidth: 560 },
      },
    },
    MuiDialogTitle: { styleOverrides: { root: { ...type('page-title'), padding: '18px 20px 12px' } } },
    // A zero top padding right under the title clips the first field's label in the scroll area. Divided
    // content keeps 16 top and bottom; undivided content keeps at least 8.
    MuiDialogContent: {
      styleOverrides: {
        root: { padding: '8px 20px 16px', '.MuiDialogTitle-root + &': { paddingTop: 8 } },
        dividers: { padding: '16px 20px' },
      },
    },
    MuiDialogContentText: { styleOverrides: { root: { fontSize: px(typeStyle.label.fontSize) } } },
    MuiDialogActions: {
      styleOverrides: {
        root: ({ theme }) => ({
          padding: '13px 20px',
          gap: SP['2'],
          borderTop: `1px solid ${theme.palette.probe.borderSoft}`,
          backgroundColor: theme.palette.probe.bgSubtle,
          '& > :not(:first-of-type)': { marginLeft: 0 },
        }),
      },
    },
    MuiMenu: {
      styleOverrides: { paper: ({ theme }) => ({ borderRadius: R.md, boxShadow: shadow['shadow-popover'], border: `1px solid ${theme.palette.divider}` }) },
    },
    MuiPopover: {
      styleOverrides: { paper: ({ theme }) => ({ borderRadius: R.md, boxShadow: shadow['shadow-popover'], border: `1px solid ${theme.palette.divider}` }) },
    },
    MuiDrawer: {
      styleOverrides: { paperAnchorRight: { boxShadow: shadow['shadow-drawer'] } },
    },
    MuiAlert: {
      styleOverrides: {
        root: { fontSize: px(typeStyle.label.fontSize), borderRadius: R.md, padding: '6px 12px', alignItems: 'center' },
        message: { padding: '4px 0' },
        icon: { padding: '4px 0', fontSize: 18 },
        standardError: ({ theme }) => ({
          backgroundColor: theme.palette.probe.errorBg,
          color: theme.palette.probe.errorText,
          border: `1px solid ${theme.palette.probe.errorBorder}`,
          '& .MuiAlert-icon': { color: theme.palette.error.main },
        }),
        standardSuccess: ({ theme }) => ({
          backgroundColor: alpha(theme.palette.success.main, 0.1),
          color: theme.palette.text.primary,
          border: `1px solid ${theme.palette.probe.successBorder}`,
        }),
        standardWarning: ({ theme }) => ({
          backgroundColor: alpha(theme.palette.warning.main, 0.12),
          color: theme.palette.probe.warningText,
          border: `1px solid ${alpha(theme.palette.warning.main, 0.35)}`,
        }),
        standardInfo: ({ theme }) => ({
          backgroundColor: alpha(theme.palette.primary.main, 0.08),
          color: theme.palette.primary.main,
          border: `1px solid ${theme.palette.probe.primaryOutline}`,
        }),
      },
    },
    MuiTypography: {
      defaultProps: {
        variantMapping: { help: 'span', kpi: 'span', tag: 'span', badge: 'span', micro: 'span', code: 'span' },
      },
    },
  };
}

function themeOptions(mode: PaletteMode, lang: SupportedLanguage) {
  return {
    palette: palette(mode),
    typography: typography(),
    shape: { borderRadius: R.sm },
    components: { ...controls(lang), ...surfaces() },
  };
}

/**
 * "1-20 / 48", the mockups' language-neutral form. MUI locales (koKR included) keep "of", so this is
 * applied **after** the locale.
 */
const displayedRows = ({ from, to, count }: { from: number; to: number; count: number }) =>
  `${from}–${to} / ${count < 0 ? `${to}+` : count}`;
const PAGINATION_TEXT = {
  components: {
    MuiTablePagination: { defaultProps: { labelDisplayedRows: displayedRows } },
    MuiDataGrid: { defaultProps: { localeText: { paginationDisplayedRows: displayedRows } } },
  },
};

/**
 * Builds the theme for a mode and language, with both the MUI core and DataGrid locales so pagination
 * text follows the language.
 */
export function createAppTheme(mode: PaletteMode, lang: SupportedLanguage = 'ko'): Theme {
  return createTheme(themeOptions(mode, lang), MUI_LOCALES[lang] ?? koKR, GRID_LOCALES[lang] ?? gridKoKR, PAGINATION_TEXT);
}
